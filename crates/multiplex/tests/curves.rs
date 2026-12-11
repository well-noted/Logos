//! Robustness curves: targeted ones worked by hand, random ones against their closed form
//! and against the draws they are to make.

mod common;

use common::households;
use multiplex::synthetic;
use multiplex::{
    Cascade, Criterion, Direction, Draws, Error, Experiment, MersenneTwister, Multiplex, Point,
    Targeting, Unit, shuffle,
};

/// A generator that must not be asked for anything.
struct NoDraws;

impl Draws for NoDraws {
    fn next_int(&mut self, _bound: i32) -> i32 {
        panic!("a targeted curve draws nothing")
    }
}

/// A generator that notes each bound it is asked for.
struct Noting(MersenneTwister, Vec<i32>);

impl Draws for Noting {
    fn next_int(&mut self, bound: i32) -> i32 {
        self.1.push(bound);
        self.0.next_int(bound)
    }
}

fn targeted(
    net: &Multiplex,
    cascade: Cascade,
    unit: &Unit,
    targeting: &Targeting,
    steps: &[f64],
) -> Vec<Point> {
    net.robustness_curve_by(
        cascade,
        Direction::Any,
        unit,
        targeting,
        steps,
        1,
        &mut NoDraws,
    )
    .unwrap()
}

fn means(points: &[Point]) -> Vec<f64> {
    points.iter().map(|p| p.mean).collect()
}

fn fractions(points: &[Point]) -> Vec<f64> {
    points.iter().map(|p| p.fraction).collect()
}

const QUARTERS: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

#[test]
fn households_removed_in_a_given_order() {
    let net = households();
    let order = Targeting::Nodes(vec![0, 1, 2, 3]);
    // "activity": with 10 gone, 20 is in two layers and nobody else: 2 of 10. Then nothing.
    let curve = targeted(&net, Cascade::Activity, &Unit::Nodes, &order, &QUARTERS);
    assert_eq!(fractions(&curve), QUARTERS);
    assert_eq!(means(&curve), [1.0, 0.2, 0.0, 0.0, 0.0]);
    assert!(curve.iter().all(|p| p.sd == 0.0));
    // "none": each household takes its own copies only: k = 2, 3, 2, 1, so 10, 8, 2, 0, 0.
    let curve = targeted(&net, Cascade::None, &Unit::Nodes, &order, &QUARTERS);
    assert_eq!(means(&curve), [1.0, 0.8, 0.2, 0.0, 0.0]);
    // "flow": with 10 gone, 20 has no caribou to pass on; only the kin link is left.
    let curve = targeted(&net, Cascade::Flow, &Unit::Nodes, &order, &QUARTERS);
    assert_eq!(means(&curve), [1.0, 0.0, 0.0, 0.0, 0.0]);
    // The steps in any order: each is the network with that many of the first units gone.
    let curve = targeted(
        &net,
        Cascade::Activity,
        &Unit::Nodes,
        &order,
        &[1.0, 0.0, 0.25, 0.25],
    );
    assert_eq!(means(&curve), [0.0, 1.0, 0.2, 0.2]);
    assert_eq!(fractions(&curve), [1.0, 0.0, 0.25, 0.25]);
    // No steps, no points.
    assert!(targeted(&net, Cascade::Activity, &Unit::Nodes, &order, &[]).is_empty());
}

#[test]
fn households_removed_by_rank() {
    let net = households();
    let by = |criterion| {
        means(&targeted(
            &net,
            Cascade::Activity,
            &Unit::Nodes,
            &Targeting::Ranked(criterion),
            &QUARTERS,
        ))
    };
    // Giving ranks 10, 20, 30, 40, and so does the loss of interconnectedness.
    assert_eq!(by(Criterion::OutStrength), [1.0, 0.2, 0.0, 0.0, 0.0]);
    assert_eq!(
        by(Criterion::InterconnectednessLoss),
        [1.0, 0.2, 0.0, 0.0, 0.0]
    );
    // Receiving ranks 20, 30, 10, 40. Without 20: 10 and 30 in two layers each, 4 of 10.
    assert_eq!(by(Criterion::InStrength), [1.0, 0.4, 0.0, 0.0, 0.0]);
    // Ranking again after each removal changes nothing here.
    let adaptive = |criterion| {
        means(&targeted(
            &net,
            Cascade::Activity,
            &Unit::Nodes,
            &Targeting::Adaptive(criterion),
            &QUARTERS,
        ))
    };
    assert_eq!(adaptive(Criterion::OutStrength), by(Criterion::OutStrength));
    assert_eq!(
        adaptive(Criterion::InterconnectednessLoss),
        by(Criterion::InterconnectednessLoss)
    );
}

#[test]
fn a_step_removes_the_nearest_whole_number_of_units() {
    // Seven nodes: 20% is 1.4, so one; 29% is 2.03, so two; half is 3.5, so four.
    let net = synthetic::one_node_everywhere(6);
    let order = Targeting::Nodes(vec![1, 2, 3, 4, 5, 6, 0]);
    let curve = targeted(
        &net,
        Cascade::Activity,
        &Unit::Nodes,
        &order,
        &[0.2, 0.29, 0.5],
    );
    assert_eq!(fractions(&curve), [1.0 / 7.0, 2.0 / 7.0, 4.0 / 7.0]);
    // Node 0 is in 6 layers: 30. Each leaf gone takes one: 20, 12, then 2 with four gone.
    assert_eq!(means(&curve), [20.0 / 30.0, 12.0 / 30.0, 2.0 / 30.0]);
    // Under "none" a leaf takes only its own copy, and it was in one layer.
    let curve = targeted(&net, Cascade::None, &Unit::Nodes, &order, &[0.2, 0.29, 0.5]);
    assert_eq!(means(&curve), [1.0, 1.0, 1.0]);
}

#[test]
fn groups_removed_in_order_and_by_rank() {
    let net = synthetic::flow_chain();
    let relation = Unit::Groups("relation".to_string());
    let order = Targeting::Groups(
        ["sharing", "cooperative", "feast", "trading"]
            .map(String::from)
            .to_vec(),
    );
    let steps = [0.25, 0.5, 1.0];
    // Without sharing, node 3 alone is in two layers: 2 of 6; the harvest changes nothing.
    let curve = targeted(&net, Cascade::Activity, &relation, &order, &steps);
    assert_eq!(means(&curve), [2.0 / 6.0, 2.0 / 6.0, 0.0]);
    assert_eq!(fractions(&curve), [0.25, 0.5, 1.0]);
    // By flow, losing sharing empties trading and the feast.
    let curve = targeted(&net, Cascade::Flow, &relation, &order, &steps);
    assert_eq!(means(&curve), [0.0, 0.0, 0.0]);
    // Every layer has two nodes, so the node count ranks the relations in sorted order:
    // cooperative first, which leaves nodes 2 and 3 in two layers each.
    let curve = targeted(
        &net,
        Cascade::Activity,
        &relation,
        &Targeting::Ranked(Criterion::NodeCount),
        &steps,
    );
    assert_eq!(means(&curve), [4.0 / 6.0, 2.0 / 6.0, 0.0]);
    // One resource: all or nothing.
    let curve = targeted(
        &net,
        Cascade::Activity,
        &Unit::Groups("resource".to_string()),
        &Targeting::Ranked(Criterion::TotalStrength),
        &[0.0, 0.4, 0.5, 1.0],
    );
    assert_eq!(means(&curve), [1.0, 1.0, 0.0, 0.0]);
    assert_eq!(fractions(&curve), [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn some_of_the_nodes() {
    let net = households();
    // Households 20 and 30 only, 30 first. Without 30: k = 2, 3, 0, 1, 8 of 10.
    let curve = targeted(
        &net,
        Cascade::Activity,
        &Unit::Among(vec![2, 1]),
        &Targeting::Nodes(vec![2, 1]),
        &[0.5, 1.0],
    );
    assert_eq!(means(&curve), [0.8, 0.0]);
    assert_eq!(fractions(&curve), [0.5, 1.0]);
    // Ranked among them by giving: 20 (3) before 30 (1).
    let curve = targeted(
        &net,
        Cascade::Activity,
        &Unit::Among(vec![1, 2]),
        &Targeting::Ranked(Criterion::OutStrength),
        &[0.5],
    );
    assert_eq!(means(&curve), [0.4]);
}

#[test]
fn random_loss_under_none_is_a_straight_line() {
    // Every node is in every layer, so each node gone takes the same share, whatever the
    // order: with c of 10 gone, (10 - c) / 10.
    let net = synthetic::everyone_everywhere(10, 3);
    let steps: Vec<f64> = (0..=10).map(|i| f64::from(i) / 10.0).collect();
    let mut rng = MersenneTwister::new(5);
    let line = net
        .robustness_curve_by(
            Cascade::None,
            Direction::Any,
            &Unit::Nodes,
            &Targeting::Random,
            &steps,
            20,
            &mut rng,
        )
        .unwrap();
    for (c, point) in line.iter().enumerate() {
        assert_eq!(point.fraction, c as f64 / 10.0);
        assert!((point.mean - (10 - c) as f64 / 10.0).abs() < 1e-12, "{c}");
        assert!(point.sd < 1e-12, "{c}");
    }
    // Under "activity" a node also loses a layer when both its ring neighbors are gone, so
    // the curve lies on or below the line, and below it somewhere.
    let mut rng = MersenneTwister::new(5);
    let bent = net
        .robustness_curve_by(
            Cascade::Activity,
            Direction::Any,
            &Unit::Nodes,
            &Targeting::Random,
            &steps,
            20,
            &mut rng,
        )
        .unwrap();
    for (a, b) in bent.iter().zip(&line) {
        assert!(a.mean <= b.mean + 1e-12);
    }
    assert!(bent[5].mean < line[5].mean - 0.01);
    assert!(bent[5].sd > 0.0);
    assert_eq!(bent[0].mean, 1.0);
    assert_eq!(bent[10].mean, 0.0);
}

#[test]
fn a_random_curve_is_its_shuffles() {
    let net = synthetic::seeded(9, 2, 2, 8, 31);
    let steps = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    let runs = 4;
    let mut rng = Noting(MersenneTwister::new(77), Vec::new());
    let curve = net
        .robustness_curve(&Unit::Nodes, &Targeting::Random, &steps, runs, &mut rng)
        .unwrap();
    // One shuffle of the nine nodes per run: draws below 9, 8, ..., 2.
    let one_run: Vec<i32> = (2..=9).rev().collect();
    assert_eq!(rng.1, one_run.repeat(runs));

    // The same by hand: shuffle who order, remove from the front, average over the runs.
    let mut rng = MersenneTwister::new(77);
    let mut values = vec![Vec::new(); steps.len()];
    for _ in 0..runs {
        let mut order: Vec<usize> = (0..9).collect();
        shuffle(&mut order, &mut rng);
        for (step, count) in [0, 3, 6, 9].into_iter().enumerate() {
            let mut experiment = Experiment::new(&net);
            for &node in &order[..count] {
                experiment.remove_node(node);
            }
            values[step].push(experiment.relative_interconnectedness());
        }
    }
    for (step, point) in curve.iter().enumerate() {
        let xs = &values[step];
        let mean = xs.iter().fold(0.0, |sum, x| sum + x) / runs as f64;
        let squares = xs.iter().fold(0.0, |sum, x| sum + (x - mean) * (x - mean));
        assert_eq!(point.mean.to_bits(), mean.to_bits(), "step {step}");
        assert_eq!(
            point.sd.to_bits(),
            (squares / (runs - 1) as f64).sqrt().to_bits(),
            "step {step}"
        );
    }
    // The same seed gives the same curve; one run has no deviation.
    let again = net
        .robustness_curve(
            &Unit::Nodes,
            &Targeting::Random,
            &steps,
            runs,
            &mut MersenneTwister::new(77),
        )
        .unwrap();
    assert_eq!(again, curve);
    let single = net
        .robustness_curve(
            &Unit::Nodes,
            &Targeting::Random,
            &steps,
            1,
            &mut MersenneTwister::new(77),
        )
        .unwrap();
    assert!(single.iter().all(|p| p.sd == 0.0));

    // Groups are shuffled in sorted order: two relations, one draw a run.
    let mut rng = Noting(MersenneTwister::new(77), Vec::new());
    net.robustness_curve(
        &Unit::Groups("relation".to_string()),
        &Targeting::Random,
        &[0.5],
        3,
        &mut rng,
    )
    .unwrap();
    assert_eq!(rng.1, [2, 2, 2]);
}

#[test]
fn ranking_again_after_each_removal() {
    // By hand: remove the node with the most links on the network as it stands, each time.
    let net = synthetic::seeded(10, 2, 3, 9, 8);
    let steps: Vec<f64> = (0..=10).map(|i| f64::from(i) / 10.0).collect();
    let curve = targeted(
        &net,
        Cascade::Activity,
        &Unit::Nodes,
        &Targeting::Adaptive(Criterion::Degree),
        &steps,
    );
    let mut experiment = Experiment::with_rules(&net, Cascade::Activity, Direction::Any);
    let mut by_hand = vec![1.0];
    for _ in 0..10 {
        let next = experiment
            .rank_nodes(Criterion::Degree, &experiment.nodes_left())
            .unwrap()[0];
        experiment.remove_node(next);
        by_hand.push(experiment.relative_interconnectedness());
    }
    assert_eq!(means(&curve), by_hand);
    // It is not the order ranked once, on this network.
    let once = targeted(
        &net,
        Cascade::Activity,
        &Unit::Nodes,
        &Targeting::Ranked(Criterion::Degree),
        &steps,
    );
    assert_eq!(once[0].mean, 1.0);
    assert_eq!(once[10].mean, 0.0);
}

#[test]
fn what_a_curve_refuses() {
    let net = households();
    let mut rng = MersenneTwister::new(1);
    let mut curve = |unit: &Unit, targeting: &Targeting, steps: &[f64], runs: usize| {
        net.robustness_curve(unit, targeting, steps, runs, &mut rng)
    };
    let argument = |result: Result<Vec<Point>, Error>| matches!(result, Err(Error::Argument(_)));
    // No runs, a step out of range, a step that is not a number.
    assert!(argument(curve(&Unit::Nodes, &Targeting::Random, &[0.5], 0)));
    assert!(argument(curve(&Unit::Nodes, &Targeting::Random, &[1.5], 3)));
    assert!(argument(curve(
        &Unit::Nodes,
        &Targeting::Random,
        &[-0.1],
        3
    )));
    assert!(argument(curve(
        &Unit::Nodes,
        &Targeting::Random,
        &[f64::NAN],
        3
    )));
    // Units that are not there.
    assert!(argument(curve(
        &Unit::Among(vec![9]),
        &Targeting::Random,
        &[0.5],
        3
    )));
    assert!(argument(curve(
        &Unit::Among(vec![]),
        &Targeting::Random,
        &[0.5],
        3
    )));
    assert_eq!(
        curve(
            &Unit::Groups("season".to_string()),
            &Targeting::Random,
            &[0.5],
            3
        ),
        Err(Error::UnknownAttribute("season".to_string()))
    );
    // Orders: of the wrong kind, with a stranger, with a repeat, too short for the last step.
    let groups = Unit::Groups("relation".to_string());
    assert!(argument(curve(
        &groups,
        &Targeting::Nodes(vec![0]),
        &[0.5],
        1
    )));
    assert!(argument(curve(
        &Unit::Nodes,
        &Targeting::Groups(vec!["kin".to_string()]),
        &[0.5],
        1
    )));
    assert!(argument(curve(
        &Unit::Nodes,
        &Targeting::Nodes(vec![0, 7]),
        &[0.5],
        1
    )));
    assert!(argument(curve(
        &Unit::Nodes,
        &Targeting::Nodes(vec![0, 0]),
        &[0.5],
        1
    )));
    assert!(argument(curve(
        &Unit::Nodes,
        &Targeting::Nodes(vec![0]),
        &[0.5],
        1
    )));
    assert!(curve(&Unit::Nodes, &Targeting::Nodes(vec![0]), &[0.25], 1).is_ok());
    // Criteria that don't fit the unit.
    assert!(argument(curve(
        &Unit::Nodes,
        &Targeting::Ranked(Criterion::NodeCount),
        &[0.5],
        1
    )));
    assert!(argument(curve(
        &groups,
        &Targeting::Ranked(Criterion::Participation),
        &[0.5],
        1
    )));
    // A removed node can't be among the units; a network with nothing to lose has no curve.
    let mut damaged = households();
    damaged.remove_nodes(&[3]);
    assert!(matches!(
        damaged.robustness_curve(
            &Unit::Among(vec![3]),
            &Targeting::Random,
            &[0.5],
            1,
            &mut MersenneTwister::new(1)
        ),
        Err(Error::Argument(_))
    ));
    assert!(matches!(
        synthetic::empty_layers(4, 2).robustness_curve(
            &Unit::Nodes,
            &Targeting::Random,
            &[0.5],
            1,
            &mut MersenneTwister::new(1)
        ),
        Err(Error::Undefined(_))
    ));
}

#[test]
fn the_words_of_the_experiments() {
    for cascade in [Cascade::None, Cascade::Activity, Cascade::Flow] {
        assert_eq!(Cascade::parse(cascade.word()), Ok(cascade));
    }
    assert!(Cascade::parse("domino").is_err());
    for criterion in [
        Criterion::OutStrength,
        Criterion::InStrength,
        Criterion::TotalStrength,
        Criterion::LayerCount,
        Criterion::Degree,
        Criterion::Participation,
        Criterion::NodeCount,
        Criterion::InterconnectednessLoss,
    ] {
        assert_eq!(Criterion::parse(criterion.word()), Ok(criterion));
    }
    assert!(Criterion::parse("betweenness").is_err());
}
