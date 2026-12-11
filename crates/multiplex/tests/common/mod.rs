//! A small network the tests work by hand: four households (who 10, 20, 30 and 40), two
//! directed sharing layers and an undirected kin layer.
//!
//! ```text
//! caribou-sharing   10 -> 20 (5)   10 -> 30 (3)   20 -> 30 (2)
//! moose-sharing     10 -> 20 (4)   30 -> 10 (1)
//! kin               20 -- 40 (1)
//! ```
//!
//! Household 10 has no source of caribou and household 30 none of moose, so the flow rule
//! takes them to harvest those themselves. No layer has a role, so both sharing layers
//! redistribute.

use multiplex::{Edge, Layer, Multiplex};

pub fn edge(from: usize, to: usize, weight: f64) -> Edge {
    Edge { from, to, weight }
}

pub fn households() -> Multiplex {
    let mut net = Multiplex::new(
        vec![10, 20, 30, 40],
        vec![
            Layer::new(
                "caribou-sharing",
                true,
                vec![edge(0, 1, 5.0), edge(0, 2, 3.0), edge(1, 2, 2.0)],
            ),
            Layer::new(
                "moose-sharing",
                true,
                vec![edge(0, 1, 4.0), edge(2, 0, 1.0)],
            ),
            Layer::new("kin", false, vec![edge(1, 3, 1.0)]),
        ],
    )
    .unwrap();
    net.set_layer_attributes(0, &[("resource", "caribou"), ("relation", "sharing")]);
    net.set_layer_attributes(1, &[("resource", "moose"), ("relation", "sharing")]);
    net.set_layer_attributes(2, &[("relation", "kin")]);
    net
}
