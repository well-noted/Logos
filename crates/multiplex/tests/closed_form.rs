//! Level 3 of the conformance suite: the test networks of `multiplex::synthetic` against their
//! closed-form answers, exactly.

use multiplex::synthetic;
use multiplex::{Direction, Error, Method};

use Direction::{Any, In, Out};

const METHODS: [Method; 2] = [Method::PearsonOnRanks, Method::NoTiesFormula];

#[test]
fn one_node_in_every_layer_gives_one_over_n() {
    for layers in [2, 3, 7, 12] {
        let mut net = synthetic::one_node_everywhere(layers);
        let n = (layers + 1) as f64;
        assert_eq!(net.interconnectedness(), 1.0 / n, "{layers} layers");
        assert_eq!(net.layer_count(0, Any), layers);
        assert_eq!(net.participation(0, Any), 1.0);
        assert_eq!(net.participation(0, Out), 1.0);
        for other in 1..=layers {
            assert_eq!(net.layer_count(other, Any), 1);
            assert_eq!(net.participation(other, Any), 0.0);
        }
        // Node 0 only gives: nobody receives in two layers.
        net.set_activity(In);
        assert_eq!(net.interconnectedness(), 0.0);
        assert!(matches!(
            net.relative_interconnectedness(),
            Err(Error::Undefined(_))
        ));
        net.set_activity(Out);
        assert_eq!(net.interconnectedness(), 1.0 / n);
    }
}

#[test]
fn every_node_in_every_layer_gives_one() {
    for (nodes, layers) in [(3, 2), (5, 4), (10, 9), (218, 36)] {
        let mut net = synthetic::everyone_everywhere(nodes, layers);
        for direction in Direction::ALL {
            net.set_activity(direction);
            assert_eq!(
                net.interconnectedness(),
                1.0,
                "{nodes} nodes, {layers} layers"
            );
            assert_eq!(net.relative_interconnectedness(), Ok(1.0));
        }
        assert_eq!(net.layer_overlap(0, layers - 1), 1.0);
        assert_eq!(net.edge_overlap(), 1.0);
        assert_eq!(net.components().len(), 1);
        assert_eq!(net.largest_component_share(), 1.0);
        // Every node gives the same in a layer: no correlation is defined.
        assert!(matches!(
            net.layer_correlation(0, 1, Out, Out),
            Err(Error::Undefined(_))
        ));
    }
}

#[test]
fn a_star_in_every_layer_has_participation_one() {
    for (leaves, layers) in [(1, 2), (4, 3), (9, 5), (30, 7)] {
        let net = synthetic::star_stack(leaves, layers);
        for node in 0..=leaves {
            for direction in Direction::ALL {
                assert_eq!(
                    net.participation(node, direction),
                    1.0,
                    "{leaves} leaves, {layers} layers, node {node}"
                );
                assert_eq!(net.weighted_participation(node, direction), 1.0);
            }
        }
        assert_eq!(net.degree(0, Any), (leaves * layers) as u64);
        assert_eq!(net.aggregate_degree(0, Any), leaves);
        assert_eq!(net.pair_overlap(0, leaves), layers);
        assert_eq!(net.interconnectedness(), 1.0);
    }
}

#[test]
fn two_identical_layers_overlap_and_correlate_fully() {
    for nodes in [3, 4, 10, 57] {
        let mut net = synthetic::twin_layers(nodes);
        assert_eq!(net.layer_overlap(0, 1), 1.0);
        assert_eq!(net.edge_overlap(), 1.0);
        for method in METHODS {
            net.set_correlation_method(method);
            for direction in Direction::ALL {
                assert_eq!(
                    net.layer_correlation(0, 1, direction, direction),
                    Ok(1.0),
                    "{nodes} nodes, {method:?}, {direction:?}"
                );
            }
            assert_eq!(net.correlation_matrix(Out, Out), [[1.0, 1.0], [1.0, 1.0]]);
        }
    }
}

#[test]
fn two_reversed_layers_correlate_at_minus_one() {
    for nodes in [3, 4, 10, 57] {
        let mut net = synthetic::reversed_layers(nodes);
        assert_eq!(net.layer_overlap(0, 1), 1.0);
        for method in METHODS {
            net.set_correlation_method(method);
            for direction in [Out, In] {
                assert_eq!(
                    net.layer_correlation(0, 1, direction, direction),
                    Ok(-1.0),
                    "{nodes} nodes, {method:?}, {direction:?}"
                );
            }
            assert_eq!(net.correlation_matrix(Out, Out), [[1.0, -1.0], [-1.0, 1.0]]);
        }
    }
}

#[test]
fn layers_without_links_have_no_correlation() {
    let mut net = synthetic::empty_layers(6, 3);
    assert_eq!(net.interconnectedness(), 0.0);
    assert_eq!(net.layer_overlap(0, 1), 0.0);
    assert_eq!(net.edge_overlap(), 0.0);
    assert_eq!(net.components().len(), 6);
    assert_eq!(net.largest_component_share(), 1.0 / 6.0);
    for method in METHODS {
        net.set_correlation_method(method);
        assert!(matches!(
            net.layer_correlation(0, 1, Out, Out),
            Err(Error::Undefined(_))
        ));
        let matrix = net.correlation_matrix(Any, Any);
        assert_eq!(matrix.len(), 3);
        assert!(matrix.iter().flatten().all(|value| value.is_nan()));
    }
    for node in 0..6 {
        assert_eq!(net.layer_count(node, Any), 0);
        assert_eq!(net.participation(node, Any), 0.0);
    }
}

#[test]
fn the_supply_chain_as_built() {
    let net = synthetic::flow_chain();
    assert_eq!(net.layer_counts(Any), [1, 2, 2, 2, 1]);
    assert_eq!(net.interlayer_links(), 6);
    assert_eq!(net.interconnectedness(), 6.0 / (5.0 * 4.0 * 3.0));
    assert_eq!(net.groups("role").unwrap(), ["produce", "redistribute"]);
    assert_eq!(net.layers_where("role", "redistribute").unwrap(), [1, 2, 3]);
    assert_eq!(net.groups("resource").unwrap(), ["caribou"]);
}

#[test]
fn a_seeded_network_repeats() {
    let a = synthetic::seeded(12, 3, 2, 10, 2016);
    let b = synthetic::seeded(12, 3, 2, 10, 2016);
    assert_eq!(a, b);
    assert_ne!(a, synthetic::seeded(12, 3, 2, 10, 2017));
    assert_eq!(a.layers().len(), 6);
    assert_eq!(a.layers()[3].name, "r2-s2");
    assert_eq!(a.groups("resource").unwrap(), ["r1", "r2", "r3"]);
    assert_eq!(a.layers_where("role", "produce").unwrap(), [0, 2, 4]);
    for layer in a.layers() {
        assert_eq!(layer.edges.len(), 10);
        for edge in &layer.edges {
            assert_ne!(edge.from, edge.to);
            assert!((1.0..=20.0).contains(&edge.weight));
        }
    }
}
