//! The files of `corpus/multiplex/`: a seeded test network as an edge list with its layer key,
//! and robustness curves recorded on it, random draws included, for every implementation to
//! reproduce to the bit.
//!
//! `cargo run -p multiplex --example make_cases -- corpus/multiplex` writes the files,
//! and `tests/corpus.rs` fails when they are not what this module makes, so a change in any
//! measure, cascade, ranking or draw order shows as a difference.

use crate::curve::{Targeting, Unit};
use crate::edgelist::{EdgeList, LayerKey};
use crate::network::{Cascade, Direction, Multiplex};
use crate::removal::Criterion;
use crate::rng::MersenneTwister;
use crate::synthetic;

/// The recorded network: 30 nodes, 3 resources by 4 relations, 40 links a layer, seed 2016.
pub fn network() -> Multiplex {
    synthetic::seeded(30, 3, 4, 40, 2016)
}

/// One recorded curve: its name, rules, what it removes and how, the steps as a number of
/// equal parts (0, 1/parts, ..., 1), the runs and the seed.
pub struct Case {
    pub name: &'static str,
    pub cascade: Cascade,
    pub activity: Direction,
    pub unit: Unit,
    pub targeting: Targeting,
    pub parts: usize,
    pub runs: usize,
    pub seed: u32,
}

/// The recorded curves.
pub fn cases() -> Vec<Case> {
    let case = |name, cascade, activity, unit, targeting, parts, runs, seed| Case {
        name,
        cascade,
        activity,
        unit,
        targeting,
        parts,
        runs,
        seed,
    };
    let groups = |attribute: &str| Unit::Groups(attribute.to_string());
    use Cascade::{Activity, Flow};
    use Direction::{Any, In, Out};
    vec![
        case(
            "nodes-random-none",
            Cascade::None,
            Any,
            Unit::Nodes,
            Targeting::Random,
            10,
            25,
            1,
        ),
        case(
            "nodes-random-activity",
            Activity,
            Any,
            Unit::Nodes,
            Targeting::Random,
            10,
            25,
            1,
        ),
        case(
            "nodes-random-flow",
            Flow,
            Any,
            Unit::Nodes,
            Targeting::Random,
            10,
            25,
            1,
        ),
        case(
            "nodes-random-activity-out",
            Activity,
            Out,
            Unit::Nodes,
            Targeting::Random,
            10,
            25,
            4,
        ),
        case(
            "nodes-random-flow-in",
            Flow,
            In,
            Unit::Nodes,
            Targeting::Random,
            10,
            25,
            5,
        ),
        case(
            "some-nodes-random-activity",
            Activity,
            Any,
            Unit::Among((0..30).step_by(2).collect()),
            Targeting::Random,
            5,
            25,
            6,
        ),
        case(
            "relations-random-activity",
            Activity,
            Any,
            groups("relation"),
            Targeting::Random,
            4,
            25,
            2,
        ),
        case(
            "resources-random-flow",
            Flow,
            Any,
            groups("resource"),
            Targeting::Random,
            3,
            25,
            3,
        ),
        case(
            "nodes-out-strength-activity",
            Activity,
            Any,
            Unit::Nodes,
            Targeting::Ranked(Criterion::OutStrength),
            10,
            1,
            0,
        ),
        case(
            "nodes-loss-flow",
            Flow,
            Any,
            Unit::Nodes,
            Targeting::Ranked(Criterion::InterconnectednessLoss),
            10,
            1,
            0,
        ),
        case(
            "nodes-adaptive-degree-activity",
            Activity,
            Any,
            Unit::Nodes,
            Targeting::Adaptive(Criterion::Degree),
            10,
            1,
            0,
        ),
        case(
            "nodes-participation-none",
            Cascade::None,
            Any,
            Unit::Nodes,
            Targeting::Ranked(Criterion::Participation),
            10,
            1,
            0,
        ),
        case(
            "relations-node-count-flow",
            Flow,
            Any,
            groups("relation"),
            Targeting::Ranked(Criterion::NodeCount),
            4,
            1,
            0,
        ),
        case(
            "resources-total-strength-activity",
            Activity,
            Any,
            groups("resource"),
            Targeting::Ranked(Criterion::TotalStrength),
            3,
            1,
            0,
        ),
    ]
}

/// The steps of a case: 0, 1/parts, ..., 1.
pub fn steps(parts: usize) -> Vec<f64> {
    (0..=parts).map(|i| i as f64 / parts as f64).collect()
}

/// The recorded curves as text. Each case is a line `case` with its name and settings, then
/// one line per step: the fraction removed, the mean relative interconnectedness and its
/// standard deviation, each as the 16 hexadecimal digits of the number's bits, and after `#`
/// the same in decimal for a reader.
pub fn recorded() -> String {
    let net = network();
    let mut text = String::from(
        "# Robustness curves on corpus/multiplex/seeded.edges, recorded by multiplex.\n\
         # case name cascade activity unit targeting runs seed\n\
         # then per step: fraction mean sd, as the bits of each number in hexadecimal\n",
    );
    for case in cases() {
        let unit = match &case.unit {
            Unit::Nodes => "nodes".to_string(),
            Unit::Among(nodes) => format!("among:{}", nodes.len()),
            Unit::Groups(attribute) => attribute.clone(),
        };
        let targeting = match &case.targeting {
            Targeting::Random => "random".to_string(),
            Targeting::Ranked(criterion) => criterion.word().to_string(),
            Targeting::Adaptive(criterion) => format!("adaptive:{}", criterion.word()),
            Targeting::Nodes(_) | Targeting::Groups(_) => "listed".to_string(),
        };
        text.push_str(&format!(
            "case {} {} {} {} {} {} {}\n",
            case.name,
            case.cascade.word(),
            case.activity.word(),
            unit,
            targeting,
            case.runs,
            case.seed
        ));
        let mut rng = MersenneTwister::new(case.seed);
        let curve = net
            .robustness_curve_by(
                case.cascade,
                case.activity,
                &case.unit,
                &case.targeting,
                &steps(case.parts),
                case.runs,
                &mut rng,
            )
            .expect("a recorded case runs");
        for point in curve {
            text.push_str(&format!(
                "{:016x} {:016x} {:016x} # {} {} {}\n",
                point.fraction.to_bits(),
                point.mean.to_bits(),
                point.sd.to_bits(),
                point.fraction,
                point.mean,
                point.sd
            ));
        }
    }
    text
}

/// The files of `corpus/multiplex/`, as names and contents.
pub fn files() -> Vec<(&'static str, String)> {
    let net = network();
    vec![
        ("seeded.edges", EdgeList::of(&net).write()),
        (
            "seeded.layers",
            LayerKey::of(&net).write().expect("single words"),
        ),
        ("recorded.txt", recorded()),
    ]
}
