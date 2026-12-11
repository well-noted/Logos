//! Removals, the three cascades, ranking and snapshots, on networks small enough to work by
//! hand.

mod common;

use common::{edge, households};
use multiplex::synthetic;
use multiplex::{Cascade, Criterion, Direction, Error, Experiment, Layer, Multiplex};

const CASCADES: [Cascade; 3] = [Cascade::None, Cascade::Activity, Cascade::Flow];

fn with(mut net: Multiplex, cascade: Cascade) -> Multiplex {
    net.set_cascade(cascade);
    net
}

fn links(net: &Multiplex) -> Vec<usize> {
    net.layers().iter().map(|l| l.edges.len()).collect()
}

#[test]
fn removing_the_producer_of_the_supply_chain() {
    // "none": only node 0's copy goes, and it was in one layer.
    let mut net = with(synthetic::flow_chain(), Cascade::None);
    assert_eq!(net.remove_nodes(&[0]), 1);
    assert_eq!(links(&net), [0, 1, 1, 1]);
    assert_eq!(net.interlayer_links(), 6);
    assert_eq!(net.relative_interconnectedness(), Ok(1.0));
    assert!(net.is_removed(0));
    assert!(!net.is_removed(1));

    // "activity": node 1 has no link left in the harvest layer.
    let mut net = with(synthetic::flow_chain(), Cascade::Activity);
    assert_eq!(net.remove_nodes(&[0]), 1);
    assert_eq!(links(&net), [0, 1, 1, 1]);
    assert_eq!(net.interlayer_links(), 4);
    assert_eq!(net.relative_interconnectedness(), Ok(4.0 / 6.0));

    // "flow": the three redistributing layers empty in turn.
    let mut net = with(synthetic::flow_chain(), Cascade::Flow);
    assert_eq!(net.remove_nodes(&[0]), 4);
    assert_eq!(links(&net), [0, 0, 0, 0]);
    assert_eq!(net.relative_interconnectedness(), Ok(0.0));
    // Only the node asked for is marked; the others lost their links, not their place.
    assert_eq!(
        (0..5).map(|i| net.is_removed(i)).collect::<Vec<_>>(),
        [true, false, false, false, false]
    );
}

#[test]
fn removing_other_nodes_of_the_supply_chain_by_flow() {
    // The middle: node 3 loses its only source, so its feast link goes too.
    let mut net = with(synthetic::flow_chain(), Cascade::Flow);
    assert_eq!(net.remove_nodes(&[2]), 3);
    assert_eq!(links(&net), [1, 0, 0, 0]);
    assert_eq!(net.interlayer_links(), 0);
    // The end of the chain: nobody depends on it.
    let mut net = with(synthetic::flow_chain(), Cascade::Flow);
    assert_eq!(net.remove_nodes(&[4]), 1);
    assert_eq!(links(&net), [1, 1, 1, 0]);
    assert_eq!(net.relative_interconnectedness(), Ok(4.0 / 6.0));
    // The second harvester: a link in a producing layer is a source for both its ends, so
    // node 0 was supplied too; everything downstream of node 1 goes.
    let mut net = with(synthetic::flow_chain(), Cascade::Flow);
    assert_eq!(net.remove_nodes(&[1]), 4);
    assert_eq!(links(&net), [0, 0, 0, 0]);
    // Removing twice removes nothing more.
    assert_eq!(net.remove_nodes(&[1]), 0);
    assert_eq!(net.remove_nodes(&[]), 0);
    // Unless the model has given the node links again: they go, and it stays marked.
    let mut edges: Vec<_> = net.layers().iter().map(|l| l.edges.clone()).collect();
    edges[1].push(edge(1, 2, 40.0));
    net.replace_links(edges).unwrap();
    assert_eq!(net.remove_nodes(&[1]), 1);
    assert_eq!(links(&net), [0, 0, 0, 0]);
    assert!(net.is_removed(1));
}

#[test]
fn removing_layers_and_groups() {
    for cascade in CASCADES {
        let mut net = with(synthetic::flow_chain(), cascade);
        let removed = net.remove_layers(&[1]);
        assert!(net.is_layer_removed(1));
        assert!(!net.is_layer_removed(0));
        if cascade == Cascade::Flow {
            // Without sharing, node 2 has no caribou to trade, and node 3 none for the feast.
            assert_eq!(removed, 3, "{cascade:?}");
            assert_eq!(links(&net), [1, 0, 0, 0]);
            assert_eq!(net.interlayer_links(), 0);
        } else {
            // Nodes 1 and 2 are in one layer each now; node 3 is still in two.
            assert_eq!(removed, 1, "{cascade:?}");
            assert_eq!(links(&net), [1, 0, 1, 1]);
            assert_eq!(net.interlayer_links(), 2);
            assert_eq!(net.relative_interconnectedness(), Ok(2.0 / 6.0));
        }
        // The same by the group.
        let mut by_group = with(synthetic::flow_chain(), cascade);
        assert_eq!(by_group.remove_group("relation", "sharing"), Ok(removed));
        assert_eq!(links(&by_group), links(&net));
        assert_eq!(by_group.remove_group("relation", "sharing"), Ok(0));
        assert_eq!(by_group.remove_group("relation", "barter"), Ok(0));
        assert_eq!(
            by_group.remove_group("season", "winter"),
            Err(Error::UnknownAttribute("season".to_string()))
        );
        // A group of several layers: every redistributing layer.
        let mut all = with(synthetic::flow_chain(), cascade);
        assert_eq!(all.remove_group("role", "redistribute"), Ok(3));
        assert_eq!(links(&all), [1, 0, 0, 0]);
    }
}

#[test]
fn a_node_without_a_source_at_the_start_is_taken_to_harvest() {
    // Nothing is lost on the intact network: household 10 gives caribou without receiving any.
    let net = with(households(), Cascade::Flow);
    let experiment = Experiment::new(&net);
    assert_eq!(experiment.interlayer_links(), 10);
    assert_eq!(experiment.links_removed(), 0);

    // Household 10 goes: 20 has lost its only caribou, so its caribou link to 30 goes too.
    let mut net = with(households(), Cascade::Flow);
    assert_eq!(net.remove_nodes(&[0]), 5);
    assert_eq!(links(&net), [0, 0, 1]);
    let mut net = with(households(), Cascade::Activity);
    assert_eq!(net.remove_nodes(&[0]), 4);
    assert_eq!(links(&net), [1, 0, 1]);

    // Household 30 goes: 10 has lost its moose, so its moose link to 20 goes; its caribou
    // links stay, since it never had a caribou source to lose.
    let mut net = with(households(), Cascade::Flow);
    assert_eq!(net.remove_nodes(&[2]), 4);
    assert_eq!(links(&net), [1, 0, 1]);
    assert_eq!(net.layers()[0].edges, [edge(0, 1, 5.0)]);
    // 10 is in one layer, 20 in two, 40 in one.
    assert_eq!(net.interlayer_links(), 2);

    // The kin layer has no resource: the flow rule leaves it alone.
    let mut net = with(households(), Cascade::Flow);
    assert_eq!(net.remove_nodes(&[3]), 1);
    assert_eq!(links(&net), [3, 2, 0]);
}

#[test]
fn two_nodes_that_give_to_each_other_keep_each_other_supplied() {
    // 1 -> 2 -> 3 -> 2, all sharing one resource. With node 1 gone, 2 still receives from 3
    // and 3 from 2: the rule removes a link only when its giver has no source left.
    let mut net = Multiplex::new(
        vec![1, 2, 3],
        vec![
            Layer::new(
                "sharing",
                true,
                vec![edge(0, 1, 1.0), edge(1, 2, 1.0), edge(2, 1, 1.0)],
            ),
            Layer::new("kin", false, vec![edge(1, 2, 1.0)]),
        ],
    )
    .unwrap();
    net.set_layer_attributes(0, &[("resource", "seal")]);
    net.set_cascade(Cascade::Flow);
    assert_eq!(net.remove_nodes(&[0]), 1);
    assert_eq!(links(&net), [2, 1]);
}

#[test]
fn a_layer_with_another_role_is_left_alone() {
    // 1 -> 2 sharing fish, and 2 -> 3 a contribution of fuel to the fishing: not a flow of
    // fish. With node 1 gone, node 2 has no fish, but its contribution stays.
    let build = |role: &str| {
        let mut net = Multiplex::new(
            vec![1, 2, 3],
            vec![
                Layer::new("sharing", true, vec![edge(0, 1, 1.0)]),
                Layer::new("contribution", true, vec![edge(1, 2, 1.0)]),
            ],
        )
        .unwrap();
        net.set_layer_attributes(0, &[("resource", "fish")]);
        net.set_layer_attributes(1, &[("resource", "fish"), ("role", role)]);
        net.set_cascade(Cascade::Flow);
        net
    };
    let mut net = build("support");
    assert_eq!(net.remove_nodes(&[0]), 1);
    assert_eq!(links(&net), [0, 1]);
    // As a redistributing layer it would go.
    let mut net = build("redistribute");
    assert_eq!(net.remove_nodes(&[0]), 2);
    assert_eq!(links(&net), [0, 0]);
    // And a link in a layer that is left alone is no source either: with node 3's only
    // supplier in such a layer, node 3 counts as harvesting for itself.
    let mut net = build("support");
    assert_eq!(net.remove_nodes(&[1]), 2);
}

#[test]
fn an_undirected_link_supplies_both_its_ends() {
    // 1 -- 2 undirected, then 2 -> 3 directed, one resource. Node 1 goes: node 2 loses its
    // only source and stops giving to 3.
    let mut net = Multiplex::new(
        vec![1, 2, 3],
        vec![
            Layer::new("exchange", false, vec![edge(0, 1, 1.0)]),
            Layer::new("gift", true, vec![edge(1, 2, 1.0)]),
        ],
    )
    .unwrap();
    net.set_layer_attributes(0, &[("resource", "fish")]);
    net.set_layer_attributes(1, &[("resource", "fish")]);
    net.set_cascade(Cascade::Flow);
    assert_eq!(net.remove_nodes(&[0]), 2);
    assert_eq!(links(&net), [0, 0]);
}

#[test]
fn the_cascade_none_keeps_the_copies_of_the_reference() {
    // Household 40 goes. It was in one layer, so nothing is lost under "none"; under
    // "activity" household 20 is no longer in the kin layer: 2 + 2 + 2 of 10.
    let mut net = with(households(), Cascade::None);
    assert_eq!(net.remove_nodes(&[3]), 1);
    assert_eq!(net.relative_interconnectedness(), Ok(1.0));
    let mut other = with(households(), Cascade::Activity);
    assert_eq!(other.remove_nodes(&[3]), 1);
    assert_eq!(other.relative_interconnectedness(), Ok(0.6));
    // The measures that take a direction read the links either way.
    assert_eq!(net.layer_count(1, Direction::Any), 2);

    // Household 10 goes too: its two copies, 2 of 10.
    assert_eq!(net.remove_nodes(&[0]), 4);
    assert_eq!(net.relative_interconnectedness(), Ok(0.8));
    // A layer goes: households 20 and 30 lose a copy each (3 to 2 and 2 to 1): 2 of 10 left.
    assert_eq!(net.remove_layers(&[0]), 1);
    assert_eq!(net.interlayer_links(), 2);

    // Under "none" the model's own changes don't count until a snapshot is taken.
    let mut net = with(households(), Cascade::None);
    net.replace_links(vec![vec![], vec![], vec![]]).unwrap();
    assert_eq!(net.relative_interconnectedness(), Ok(1.0));
    net.snapshot("empty");
    assert_eq!(net.interlayer_links(), 0);
    assert!(net.relative_interconnectedness().is_err());
}

#[test]
fn ranking_nodes() {
    let net = households();
    let rank = |criterion| net.rank_nodes(criterion).unwrap();
    // Giving: 12, 3 (the kin link counts both ways), 1, 1.
    assert_eq!(rank(Criterion::OutStrength), [0, 1, 2, 3]);
    // Receiving: 1, 10, 5, 1.
    assert_eq!(rank(Criterion::InStrength), [1, 2, 0, 3]);
    // All links: 13, 12, 6, 1.
    assert_eq!(rank(Criterion::TotalStrength), [0, 1, 2, 3]);
    // Layers: 2, 3, 2, 1.
    assert_eq!(rank(Criterion::LayerCount), [1, 0, 2, 3]);
    // Links: 4, 4, 3, 1.
    assert_eq!(rank(Criterion::Degree), [0, 1, 2, 3]);
    // Participation: 0.75, 0.9375, 2/3, 0.
    assert_eq!(rank(Criterion::Participation), [1, 0, 2, 3]);
    // Losses on the intact network: 8, 6, 2, 4. With 10 gone: 2, 2, 2, so 20 by its who.
    assert_eq!(rank(Criterion::InterconnectednessLoss), [0, 1, 2, 3]);
    assert!(net.rank_nodes(Criterion::NodeCount).is_err());

    // The layer count follows the activity direction: receiving in 1, 3, 1, 1 layers.
    let mut receiving = households();
    receiving.set_activity(Direction::In);
    assert_eq!(
        receiving.rank_nodes(Criterion::LayerCount).unwrap(),
        [1, 0, 2, 3]
    );
    // Removed nodes are not ranked.
    let mut net = households();
    net.remove_nodes(&[1]);
    assert_eq!(net.rank_nodes(Criterion::OutStrength).unwrap(), [0, 2, 3]);
}

#[test]
fn ranking_groups() {
    let net = households();
    let rank = |attribute, criterion| net.rank_groups(attribute, criterion).unwrap();
    // Nodes taking part: sharing 3 + 3, kin 2.
    assert_eq!(rank("relation", Criterion::NodeCount), ["sharing", "kin"]);
    assert_eq!(
        rank("relation", Criterion::TotalStrength),
        ["sharing", "kin"]
    );
    assert_eq!(rank("relation", Criterion::LayerCount), ["sharing", "kin"]);
    assert_eq!(rank("relation", Criterion::Degree), ["sharing", "kin"]);
    // Without sharing nothing is left (10 of 10); without kin, 4 of 10.
    assert_eq!(
        rank("relation", Criterion::InterconnectednessLoss),
        ["sharing", "kin"]
    );
    // Caribou and moose both have three nodes: sorted order decides.
    assert_eq!(rank("resource", Criterion::NodeCount), ["caribou", "moose"]);
    // Pounds: caribou 10, moose 5.
    assert_eq!(
        rank("resource", Criterion::OutStrength),
        ["caribou", "moose"]
    );
    assert_eq!(
        rank("resource", Criterion::InStrength),
        ["caribou", "moose"]
    );
    assert!(
        net.rank_groups("relation", Criterion::Participation)
            .is_err()
    );
    assert_eq!(
        net.rank_groups("season", Criterion::NodeCount),
        Err(Error::UnknownAttribute("season".to_string()))
    );
    // A group whose layers are all removed is not ranked.
    let mut net = households();
    net.remove_group("relation", "kin").unwrap();
    assert_eq!(
        net.rank_groups("relation", Criterion::NodeCount).unwrap(),
        ["sharing"]
    );
    // With household 30 gone each resource has one link left: sorted order decides.
    let mut net = households();
    net.remove_nodes(&[2]);
    assert_eq!(
        net.rank_groups("resource", Criterion::Degree).unwrap(),
        ["caribou", "moose"]
    );
}

#[test]
fn snapshots_put_everything_back() {
    for cascade in CASCADES {
        let mut net = with(synthetic::seeded(12, 3, 2, 10, 5), cascade);
        let before = net.clone();
        net.snapshot("intact");
        net.remove_nodes(&[0]);
        net.remove_layers(&[2]);
        assert!(net.is_removed(0));
        assert!(net.relative_interconnectedness().unwrap() < 1.0);

        // A snapshot of the damaged network makes it the reference.
        net.snapshot("damaged");
        assert_eq!(net.relative_interconnectedness(), Ok(1.0));
        let damaged = links(&net);

        net.restore("intact").unwrap();
        assert_eq!(net.layers(), before.layers());
        assert!(!net.is_removed(0));
        assert!(!net.is_layer_removed(2));
        assert_eq!(net.relative_interconnectedness(), Ok(1.0));
        assert_eq!(net.interlayer_links(), before.interlayer_links());

        net.restore("damaged").unwrap();
        assert_eq!(links(&net), damaged);
        assert!(net.is_removed(0));
        assert!(net.is_layer_removed(2));
        assert_eq!(net.relative_interconnectedness(), Ok(1.0));

        assert_eq!(
            net.restore("never"),
            Err(Error::UnknownSnapshot("never".to_string()))
        );
        // A name used again replaces the earlier snapshot.
        net.snapshot("intact");
        net.restore("intact").unwrap();
        assert_eq!(links(&net), damaged);
    }
}

#[test]
fn an_experiment_leaves_the_network_alone() {
    let net = with(synthetic::flow_chain(), Cascade::Flow);
    let before = net.clone();
    let mut experiment = Experiment::new(&net);
    experiment.remove_node(0);
    assert_eq!(experiment.links_removed(), 4);
    assert_eq!(experiment.relative_interconnectedness(), 0.0);
    assert!(experiment.is_removed(0));
    assert!(!experiment.is_alive(3, 0));
    assert_eq!(experiment.layer_count(1), 0);
    assert_eq!(net, before);

    // The same network by rules of the caller's choosing.
    let mut experiment = Experiment::with_rules(&net, Cascade::Activity, Direction::Out);
    // Giving: one layer each for nodes 0 to 3, so no node gives in two layers.
    assert_eq!(experiment.interlayer_links(), 0);
    assert!(experiment.relative_interconnectedness().is_nan());
    experiment.remove_layer(0);
    assert!(experiment.is_layer_removed(0));
    assert_eq!(experiment.links_removed(), 1);
}

#[test]
fn the_cascades_agree_where_they_must() {
    // On a seeded network: "none" never loses more than "activity", which never loses more
    // than "flow"; and all three agree on layer removals when no layer has a resource.
    let net = synthetic::seeded(14, 3, 3, 12, 99);
    for node in 0..14 {
        let sums: Vec<u64> = CASCADES
            .iter()
            .map(|&cascade| {
                let mut experiment = Experiment::with_rules(&net, cascade, Direction::Any);
                experiment.remove_node(node);
                experiment.interlayer_links()
            })
            .collect();
        assert!(sums[0] >= sums[1] && sums[1] >= sums[2], "{node}: {sums:?}");
    }
    let mut plain = net.clone();
    for layer in 0..9 {
        let relation = format!("s{}", layer % 3);
        plain.set_layer_attributes(layer, &[("relation", relation.as_str())]);
    }
    for layer in 0..9 {
        let sums: Vec<u64> = CASCADES
            .iter()
            .map(|&cascade| {
                let mut experiment = Experiment::with_rules(&plain, cascade, Direction::Any);
                experiment.remove_layer(layer);
                experiment.interlayer_links()
            })
            .collect();
        assert!(
            sums[0] == sums[1] && sums[1] == sums[2],
            "{layer}: {sums:?}"
        );
    }
    // What an experiment counts is what the measure counts on the network it leaves.
    for cascade in [Cascade::Activity, Cascade::Flow] {
        let mut live = with(net.clone(), cascade);
        let mut experiment = Experiment::new(&live);
        experiment.remove_node(3);
        experiment.remove_layer(4);
        let (sum, removed) = (experiment.interlayer_links(), experiment.links_removed());
        assert_eq!(live.remove_nodes(&[3]) + live.remove_layers(&[4]), removed);
        assert_eq!(live.interlayer_links(), sum, "{cascade:?}");
    }
}
