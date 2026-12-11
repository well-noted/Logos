//! Test networks with known answers (the multiplex design note, section 5, level 3). Each
//! function's documentation gives the answers; `tests/closed_form.rs` checks them.
//!
//! Nodes have the who numbers 0, 1, 2 and so on. Layers are directed unless a function says
//! otherwise.

use crate::network::{Edge, Layer, Multiplex};
use crate::rng::{Draws, MersenneTwister};

fn edge(from: usize, to: usize, weight: f64) -> Edge {
    Edge { from, to, weight }
}

fn build(nodes: usize, layers: Vec<Layer>) -> Multiplex {
    Multiplex::new((0..nodes as i64).collect(), layers).expect("a well-formed test network")
}

/// Node 0 gives to a different node in each of `layers` layers, so `layers + 1` nodes.
///
/// Node 0 is active in every layer and every other node in one, so the interconnectedness is
/// L (L − 1) / (N · L · (L − 1)) = 1 / N. Node 0's participation is 1 (one link in each layer);
/// the others' is 0.
pub fn one_node_everywhere(layers: usize) -> Multiplex {
    let made = (0..layers)
        .map(|l| Layer::new(&format!("layer-{}", l + 1), true, vec![edge(0, l + 1, 1.0)]))
        .collect();
    build(layers + 1, made)
}

/// A ring in every layer: node i gives to node i + 1, and the last to the first.
///
/// Every node is active in every layer, in every direction, so the interconnectedness is 1.
/// Every two layers have the same pairs: layer overlap 1, edge overlap 1 (with two layers or
/// more). Every node has the same strength in a layer, so no correlation is defined.
pub fn everyone_everywhere(nodes: usize, layers: usize) -> Multiplex {
    let made = (0..layers)
        .map(|l| {
            let ring = (0..nodes).map(|i| edge(i, (i + 1) % nodes, 1.0)).collect();
            Layer::new(&format!("layer-{}", l + 1), true, ring)
        })
        .collect();
    build(nodes, made)
}

/// The same star in every layer, undirected: node 0 linked with each of `leaves` others.
///
/// The hub's links spread evenly over the layers, and so do each leaf's: participation 1 for
/// every node. The hub's overlapping degree is leaves · layers and its aggregate degree is
/// leaves. Every pair of the star is linked in every layer.
pub fn star_stack(leaves: usize, layers: usize) -> Multiplex {
    let made = (0..layers)
        .map(|l| {
            let star = (1..=leaves).map(|leaf| edge(0, leaf, 1.0)).collect();
            Layer::new(&format!("layer-{}", l + 1), false, star)
        })
        .collect();
    build(leaves + 1, made)
}

/// Two layers with the same links: a path in which node i gives i + 1 to node i + 1.
///
/// Layer overlap 1, edge overlap 1, and a correlation of 1 by both methods in every pair of
/// directions that is defined. Giving: strengths 1, 2, ..., N − 1 and 0 for the last node, no
/// ties.
pub fn twin_layers(nodes: usize) -> Multiplex {
    assert!(nodes >= 3, "a path of at least three nodes");
    let path = || -> Vec<Edge> {
        (0..nodes - 1)
            .map(|i| edge(i, i + 1, (i + 1) as f64))
            .collect()
    };
    build(
        nodes,
        vec![
            Layer::new("first", true, path()),
            Layer::new("second", true, path()),
        ],
    )
}

/// Two rings over the same nodes: in `up`, node i gives i + 1; in `down`, it gives N − i.
///
/// Giving strengths are 1, 2, ..., N in one layer and N, ..., 2, 1 in the other, without ties,
/// so the correlation of giving with giving is −1 by both methods; receiving is reversed the
/// same way. The two layers have the same pairs: layer overlap 1.
pub fn reversed_layers(nodes: usize) -> Multiplex {
    let ring = |weight: &dyn Fn(usize) -> f64| -> Vec<Edge> {
        (0..nodes)
            .map(|i| edge(i, (i + 1) % nodes, weight(i)))
            .collect()
    };
    build(
        nodes,
        vec![
            Layer::new("up", true, ring(&|i| (i + 1) as f64)),
            Layer::new("down", true, ring(&|i| (nodes - i) as f64)),
        ],
    )
}

/// Layers without links.
///
/// Interconnectedness 0, every overlap 0, every node a component of its own, and no correlation
/// defined (NaN in the matrix, an error from the single reporter).
pub fn empty_layers(nodes: usize, layers: usize) -> Multiplex {
    let made = (0..layers)
        .map(|l| Layer::new(&format!("layer-{}", l + 1), true, Vec::new()))
        .collect();
    build(nodes, made)
}

/// A supply chain of one resource over five nodes and four layers, for the `"flow"` cascade:
/// nodes 0 and 1 harvest together (`harvest`, role `produce`), node 1 shares with node 2
/// (`sharing`), node 2 trades with node 3 (`trading`) and node 3 feasts node 4 (`feast`); the
/// last three layers have the role `redistribute`.
///
/// Intact, the nodes are active in 1, 2, 2, 2 and 1 layers: Σ k (k − 1) = 6. Removing node 0:
/// - `"none"`: only node 0's copy goes, and it was in one layer: still 6, relative 1.
/// - `"activity"`: node 1 has no link left in `harvest`: 4, relative 2/3.
/// - `"flow"`: node 1 has lost its only source, so its sharing link goes; then node 2 has none,
///   and its trading link goes; then node 3's feast link: every layer is empty, relative 0, and
///   four links are removed in all.
pub fn flow_chain() -> Multiplex {
    let mut net = build(
        5,
        vec![
            Layer::new("harvest", true, vec![edge(0, 1, 100.0)]),
            Layer::new("sharing", true, vec![edge(1, 2, 40.0)]),
            Layer::new("trading", true, vec![edge(2, 3, 20.0)]),
            Layer::new("feast", true, vec![edge(3, 4, 10.0)]),
        ],
    );
    for (layer, relation, role) in [
        (0, "cooperative", "produce"),
        (1, "sharing", "redistribute"),
        (2, "trading", "redistribute"),
        (3, "feast", "redistribute"),
    ] {
        net.set_layer_attributes(
            layer,
            &[
                ("resource", "caribou"),
                ("relation", relation),
                ("role", role),
            ],
        );
    }
    net
}

/// A random multiplex from a seed, for the recorded cases: `resources` × `relations` layers
/// named `r1-s1`, `r1-s2` and so on, each with the attributes `resource` (`r1`, ...),
/// `relation` (`s1`, ...) and `role` (`produce` for the first relation, `redistribute` for the
/// others), and `links` directed links per layer. Each link's ends are drawn in turn (from,
/// then to) and drawn again when they are the same node or the layer already has that link;
/// its weight is 1 to 20, drawn after its ends.
pub fn seeded(
    nodes: usize,
    resources: usize,
    relations: usize,
    links: usize,
    seed: u32,
) -> Multiplex {
    assert!(
        nodes >= 2 && links <= nodes * (nodes - 1),
        "more links than a layer can hold"
    );
    let mut rng = MersenneTwister::new(seed);
    let mut layers = Vec::new();
    for r in 1..=resources {
        for s in 1..=relations {
            let mut edges: Vec<Edge> = Vec::new();
            while edges.len() < links {
                let from = rng.next_int(nodes as i32) as usize;
                let to = rng.next_int(nodes as i32) as usize;
                if from == to || edges.iter().any(|e| e.from == from && e.to == to) {
                    continue;
                }
                let weight = f64::from(1 + rng.next_int(20));
                edges.push(edge(from, to, weight));
            }
            let mut layer = Layer::new(&format!("r{r}-s{s}"), true, edges);
            layer.attributes = vec![
                ("resource".to_string(), format!("r{r}")),
                ("relation".to_string(), format!("s{s}")),
                (
                    "role".to_string(),
                    if s == 1 { "produce" } else { "redistribute" }.to_string(),
                ),
            ];
            layers.push(layer);
        }
    }
    build(nodes, layers)
}
