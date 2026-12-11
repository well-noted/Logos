//! Properties that hold for every multiplex and every sequence of removals, checked on random
//! ones: the code-side rung of the Lean statement of the interconnectedness
//! (`verification/lean/Logos/Multiplex/Interconnectedness.lean`).
//!
//! The Lean theorems are about a table of copies, `a i α` (node i has a copy in layer α):
//! equation 2 of Baggio et al. (2016) equals Σ k (k − 1) / (N · L · (L − 1)); it lies between
//! 0 and 1; and it never rises when copies are only taken away. What the code has to supply
//! is that its removals only take copies away, under every cascade, and that its numbers are
//! the ones the theorems speak of. That is what is checked here:
//!
//! - (a) after any removal, each node's copies are a subset of what they were;
//! - (b) `interlayer_links` is the tensor's double sum Σ_{α ≠ β} Σ_i a_iα · a_iβ, evaluated
//!   directly on the copies;
//! - (c) the interconnectedness is between 0 and 1, and the relative interconnectedness is
//!   between 0 and 1 and never rises along a sequence of removals.
//!
//! The cases come two ways, through the same check. `proptest` draws networks and removal
//! sequences and shrinks a failing one to a small one. The seeded cases draw theirs from the
//! crate's own generator, so they are the same on every run and a failure names its seed.

use multiplex::{
    Cascade, Direction, Draws, Edge, Experiment, Layer, MersenneTwister, Multiplex,
};
use proptest::prelude::*;

const CASCADES: [Cascade; 3] = [Cascade::None, Cascade::Activity, Cascade::Flow];
const RELATIONS: [&str; 3] = ["sharing", "trading", "helping"];
const RESOURCES: [&str; 2] = ["caribou", "moose"];
const ROLES: [Option<&str>; 4] = [None, Some("produce"), Some("redistribute"), Some("support")];

/// A layer to be built: its direction, its links as ends and a weight (ends are taken modulo
/// the number of nodes, so links from a node to itself and repeated links occur), and which
/// relation, resource and role it has.
#[derive(Debug, Clone)]
struct LayerPlan {
    directed: bool,
    links: Vec<(usize, usize, u8)>,
    relation: usize,
    resource: Option<usize>,
    role: usize,
}

/// A removal to be made; every number is taken modulo what there is to choose from.
#[derive(Debug, Clone)]
enum Removal {
    Nodes(Vec<usize>),
    Layer(usize),
    Group(usize),
    /// A link the model itself takes away: the layer, and the link's place in it.
    Link(usize, usize),
}

fn build(nodes: usize, plans: &[LayerPlan]) -> Multiplex {
    let layers = plans
        .iter()
        .enumerate()
        .map(|(l, plan)| {
            let edges = plan
                .links
                .iter()
                .map(|&(from, to, weight)| Edge {
                    from: from % nodes,
                    to: to % nodes,
                    weight: f64::from(weight) + 1.0,
                })
                .collect();
            let mut layer = Layer::new(&format!("layer-{l}"), plan.directed, edges);
            layer
                .attributes
                .push(("relation".to_string(), RELATIONS[plan.relation].to_string()));
            if let Some(resource) = plan.resource {
                layer
                    .attributes
                    .push(("resource".to_string(), RESOURCES[resource].to_string()));
            }
            if let Some(role) = ROLES[plan.role] {
                layer
                    .attributes
                    .push(("role".to_string(), role.to_string()));
            }
            layer
        })
        .collect();
    // Who numbers with gaps, in rising order.
    let who: Vec<i64> = (0..nodes as i64).map(|i| 3 * i + 1).collect();
    Multiplex::new(who, layers).expect("a well-formed random network")
}

fn remove(net: &mut Multiplex, removal: &Removal) {
    let (nodes, layers) = (net.nodes(), net.layers().len());
    match removal {
        Removal::Nodes(chosen) => {
            let chosen: Vec<usize> = chosen.iter().map(|n| n % nodes).collect();
            net.remove_nodes(&chosen);
        }
        Removal::Layer(layer) => {
            net.remove_layers(&[layer % layers]);
        }
        Removal::Group(value) => {
            net.remove_group("relation", RELATIONS[value % RELATIONS.len()])
                .expect("every layer has a relation");
        }
        Removal::Link(layer, link) => {
            let layer = layer % layers;
            let mut edges: Vec<Vec<Edge>> = net.layers().iter().map(|l| l.edges.clone()).collect();
            if !edges[layer].is_empty() {
                let link = link % edges[layer].len();
                edges[layer].remove(link);
                net.replace_links(edges).expect("the links that were there");
            }
        }
    }
}

/// Equation 2's numerator, evaluated as written on a table of copies: over every ordered pair
/// of different layers and every node, the product of the node's two copies.
fn tensor_sum(copies: &[bool], nodes: usize, layers: usize) -> u64 {
    let mut sum = 0;
    for alpha in 0..layers {
        for beta in 0..layers {
            if alpha == beta {
                continue;
            }
            for i in 0..nodes {
                sum += u64::from(copies[alpha * nodes + i] && copies[beta * nodes + i]);
            }
        }
    }
    sum
}

/// How many removals took a copy, and how many had a relative value to check.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Tally {
    steps: usize,
    shrank: usize,
    measured: usize,
}

/// Runs a sequence of removals on a network under one cascade and one activity direction,
/// checking (a), (b) and (c) after each. An error says which property failed, and where.
fn check(
    mut net: Multiplex,
    cascade: Cascade,
    activity: Direction,
    removals: &[Removal],
) -> Result<Tally, String> {
    net.set_cascade(cascade);
    net.set_activity(activity);
    // The reference is the network as built, in this activity direction.
    net.snapshot("start");
    let (nodes, layers) = (net.nodes(), net.layers().len());
    let mut copies = net.copies(activity);
    let mut relative = net.relative_interconnectedness().ok();
    if relative.is_some_and(|r| r != 1.0) {
        return Err(format!("the relative measure starts at {relative:?}"));
    }
    let mut tally = Tally::default();
    for (step, removal) in removals.iter().enumerate() {
        remove(&mut net, removal);
        let now = net.copies(activity);
        let at = format!("{cascade:?}, {activity:?}, step {step} ({removal:?})");

        // (a) No node has a copy it didn't have.
        if now.len() != nodes * layers {
            return Err(format!("{at}: {} copies", now.len()));
        }
        if let Some(place) = (0..now.len()).find(|&p| now[p] && !copies[p]) {
            return Err(format!(
                "{at}: node {} gained a copy in layer {}",
                place % nodes,
                place / nodes
            ));
        }

        // (b) The count of interlayer links is the tensor's double sum.
        let links = net.interlayer_links();
        if links != tensor_sum(&now, nodes, layers) {
            return Err(format!(
                "{at}: {links} interlayer links, but the double sum is {}",
                tensor_sum(&now, nodes, layers)
            ));
        }

        // (c) The interconnectedness is in [0, 1], and the same division.
        let i = net.interconnectedness();
        let expected = if layers >= 2 {
            links as f64 / (nodes * layers * (layers - 1)) as f64
        } else {
            0.0
        };
        if !(0.0..=1.0).contains(&i) || i != expected {
            return Err(format!("{at}: interconnectedness {i}, expected {expected}"));
        }
        // The relative measure is in [0, 1] and never rises; it is an error throughout when
        // the reference has no interlayer link.
        match (relative, net.relative_interconnectedness()) {
            (Some(before), Ok(after)) => {
                if !(0.0..=1.0).contains(&after) || after > before {
                    return Err(format!("{at}: relative {before} to {after}"));
                }
                relative = Some(after);
            }
            (None, Err(_)) => {}
            (before, after) => return Err(format!("{at}: relative {before:?} then {after:?}")),
        }
        tally.steps += 1;
        tally.shrank += usize::from(now != copies);
        tally.measured += usize::from(relative.is_some());
        copies = now;
    }
    Ok(tally)
}

/// The same for the private copy a robustness curve works on: after each removal its sum of
/// k (k − 1) is no larger, each node's layer count is no larger, and it is what the context
/// itself has after the same removals. Link removals are skipped: an experiment has none.
fn check_experiment(
    mut net: Multiplex,
    cascade: Cascade,
    activity: Direction,
    removals: &[Removal],
) -> Result<(), String> {
    net.set_cascade(cascade);
    net.set_activity(activity);
    net.snapshot("start");
    let (nodes, layers) = (net.nodes(), net.layers().len());
    let mut experiment = Experiment::new(&net);
    let mut live = net.clone();
    if experiment.interlayer_links() != net.interlayer_links() {
        return Err("an experiment starts with another sum than the context".to_string());
    }
    let mut sum = experiment.interlayer_links();
    let mut counts: Vec<usize> = (0..nodes).map(|i| experiment.layer_count(i)).collect();
    for (step, removal) in removals.iter().enumerate() {
        let at = format!("{cascade:?}, {activity:?}, step {step} ({removal:?})");
        match removal {
            Removal::Nodes(chosen) => {
                for node in chosen {
                    experiment.remove_node(node % nodes);
                }
            }
            Removal::Layer(layer) => experiment.remove_layer(layer % layers),
            Removal::Group(value) => {
                experiment.remove_group("relation", RELATIONS[value % RELATIONS.len()]);
            }
            Removal::Link(..) => continue,
        }
        remove(&mut live, removal);
        let now = experiment.interlayer_links();
        if now > sum {
            return Err(format!("{at}: the sum rose from {sum} to {now}"));
        }
        for (i, count) in counts.iter_mut().enumerate() {
            let after = experiment.layer_count(i);
            if after > *count {
                return Err(format!(
                    "{at}: node {i} went from {count} layers to {after}"
                ));
            }
            *count = after;
        }
        if now != live.interlayer_links() {
            return Err(format!(
                "{at}: the experiment has {now}, the context {}",
                live.interlayer_links()
            ));
        }
        sum = now;
    }
    Ok(())
}

// ---- Cases drawn by proptest --------------------------------------------------------------

fn layer_plan() -> impl Strategy<Value = LayerPlan> {
    (
        prop::bool::weighted(0.75),
        prop::collection::vec((0..12usize, 0..12usize, 0..20u8), 0..=24),
        0..RELATIONS.len(),
        prop::option::weighted(0.75, 0..RESOURCES.len()),
        0..ROLES.len(),
    )
        .prop_map(|(directed, links, relation, resource, role)| LayerPlan {
            directed,
            links,
            relation,
            resource,
            role,
        })
}

fn removal() -> impl Strategy<Value = Removal> {
    prop_oneof![
        2 => prop::collection::vec(0..12usize, 1..=2).prop_map(Removal::Nodes),
        1 => (0..6usize).prop_map(Removal::Layer),
        1 => (0..RELATIONS.len()).prop_map(Removal::Group),
        1 => (0..6usize, 0..24usize).prop_map(|(layer, link)| Removal::Link(layer, link)),
    ]
}

fn cascade() -> impl Strategy<Value = Cascade> {
    prop::sample::select(CASCADES.to_vec())
}

fn direction() -> impl Strategy<Value = Direction> {
    prop::sample::select(Direction::ALL.to_vec())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// (a), (b) and (c) for the context's own removals.
    #[test]
    fn removals_only_take_copies_away(
        nodes in 1..=12usize,
        plans in prop::collection::vec(layer_plan(), 1..=6),
        removals in prop::collection::vec(removal(), 0..=10),
        cascade in cascade(),
        activity in direction(),
    ) {
        let result = check(build(nodes, &plans), cascade, activity, &removals);
        prop_assert!(result.is_ok(), "{}", result.unwrap_err());
    }

    /// The same for an experiment, and its agreement with the context.
    #[test]
    fn an_experiment_takes_copies_away_the_same_way(
        nodes in 1..=12usize,
        plans in prop::collection::vec(layer_plan(), 1..=6),
        removals in prop::collection::vec(removal(), 0..=10),
        cascade in cascade(),
        activity in direction(),
    ) {
        let result = check_experiment(build(nodes, &plans), cascade, activity, &removals);
        prop_assert!(result.is_ok(), "{}", result.unwrap_err());
    }

    /// The numbers on any network as built, before anything is removed: the double sum, the
    /// bounds, and 1 for the relative measure where it is defined.
    #[test]
    fn the_measures_on_any_network(
        nodes in 1..=12usize,
        plans in prop::collection::vec(layer_plan(), 1..=6),
        activity in direction(),
    ) {
        let mut net = build(nodes, &plans);
        net.set_activity(activity);
        net.snapshot("start");
        let copies = net.copies(activity);
        prop_assert_eq!(net.interlayer_links(), tensor_sum(&copies, nodes, plans.len()));
        prop_assert!((0.0..=1.0).contains(&net.interconnectedness()));
        // Each node's layer count is the number of its copies.
        for (node, count) in net.layer_counts(activity).into_iter().enumerate() {
            let own = (0..plans.len()).filter(|l| copies[l * nodes + node]).count();
            prop_assert_eq!(count, own);
        }
        match net.relative_interconnectedness() {
            Ok(relative) => prop_assert_eq!(relative, 1.0),
            Err(_) => prop_assert_eq!(net.interlayer_links(), 0),
        }
    }
}

// ---- Seeded cases -------------------------------------------------------------------------

const SEEDS: u32 = 400;

fn below(rng: &mut MersenneTwister, bound: usize) -> usize {
    rng.next_int(bound as i32) as usize
}

/// A network and eight removals from a seed: 1 to 12 nodes and 1 to 6 layers.
fn seeded(seed: u32) -> (usize, Vec<LayerPlan>, Vec<Removal>) {
    let mut rng = MersenneTwister::new(seed);
    let nodes = 1 + below(&mut rng, 12);
    let layers = 1 + below(&mut rng, 6);
    let plans = (0..layers)
        .map(|_| {
            let directed = below(&mut rng, 4) != 0;
            let links = (0..below(&mut rng, 2 * nodes + 1))
                .map(|_| {
                    (
                        below(&mut rng, nodes),
                        below(&mut rng, nodes),
                        below(&mut rng, 20) as u8,
                    )
                })
                .collect();
            LayerPlan {
                directed,
                links,
                relation: below(&mut rng, RELATIONS.len()),
                resource: (below(&mut rng, 4) != 0).then(|| below(&mut rng, RESOURCES.len())),
                role: below(&mut rng, ROLES.len()),
            }
        })
        .collect();
    let removals = (0..8)
        .map(|_| match below(&mut rng, 5) {
            0 | 1 => Removal::Nodes(
                (0..1 + below(&mut rng, 2))
                    .map(|_| below(&mut rng, nodes))
                    .collect(),
            ),
            2 => Removal::Layer(below(&mut rng, layers)),
            3 => Removal::Group(below(&mut rng, RELATIONS.len())),
            _ => Removal::Link(below(&mut rng, layers), below(&mut rng, 24)),
        })
        .collect();
    (nodes, plans, removals)
}

#[test]
fn the_seeded_cases() {
    let mut total = Tally::default();
    for seed in 0..SEEDS {
        let (nodes, plans, removals) = seeded(seed);
        for cascade in CASCADES {
            for activity in Direction::ALL {
                // The same network and the same sequence under each rule.
                let tally = check(build(nodes, &plans), cascade, activity, &removals)
                    .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
                check_experiment(build(nodes, &plans), cascade, activity, &removals)
                    .unwrap_or_else(|e| panic!("seed {seed}, experiment: {e}"));
                total.steps += tally.steps;
                total.shrank += tally.shrank;
                total.measured += tally.measured;
            }
        }
    }
    assert_eq!(total.steps, SEEDS as usize * 9 * 8);
    // The sequences do take copies away, and most networks have something to measure.
    assert!(total.shrank > total.steps / 4, "{total:?}");
    assert!(total.measured > total.steps / 2, "{total:?}");
}

#[test]
fn the_relative_measure_can_pass_one_when_the_model_adds_links() {
    // The theorem's condition is that copies were only taken away since the reference. A
    // model that adds links after its snapshot is outside it, and the measure says so.
    let layer = |name: &str, edges: Vec<Edge>| Layer::new(name, true, edges);
    let link = |from, to| Edge {
        from,
        to,
        weight: 1.0,
    };
    let mut net = Multiplex::new(
        vec![1, 2, 3],
        vec![
            layer("a", vec![link(0, 1)]),
            layer("b", vec![link(0, 1)]),
            layer("c", vec![]),
        ],
    )
    .unwrap();
    assert_eq!(net.relative_interconnectedness(), Ok(1.0));
    net.replace_links(vec![vec![link(0, 1)], vec![link(0, 1)], vec![link(0, 1)]])
        .unwrap();
    // Two nodes in three layers now: 12 against 4.
    assert_eq!(net.relative_interconnectedness(), Ok(3.0));
    assert!(net.interconnectedness() <= 1.0);
}
