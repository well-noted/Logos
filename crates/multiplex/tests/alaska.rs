//! Level 4 of the conformance suite: the three Alaska networks of Baggio et al. (2016) against
//! the article and its supporting information.
//!
//! The networks are GPL data and are not in this repository. Every test here reads them from
//! the folder `LOGOS_ALASKA_DATA` names and passes without it, saying it was skipped.

use multiplex::alaska::{self, Network};
use multiplex::{
    Cascade, Criterion, Direction, Experiment, MersenneTwister, Point, Targeting, Unit,
};

/// The three networks, or nothing (with a line saying so) when the data are not at hand.
fn networks() -> Option<Vec<Network>> {
    let Some(folder) = alaska::folder() else {
        println!(
            "skipped: {} is not set. It names a folder with the three .edges files of \
             github.com/manlius/Alaska at commit {}.",
            alaska::ENVIRONMENT,
            alaska::COMMIT
        );
        return None;
    };
    Some(
        alaska::COMMUNITIES
            .iter()
            .map(|community| community.load(&folder).unwrap_or_else(|e| panic!("{e}")))
            .collect(),
    )
}

fn near(ours: f64, theirs: f64, tolerance: f64) -> bool {
    (ours - theirs).abs() <= tolerance
}

/// The relative interconnectedness after each removal of an order of nodes, from none on.
fn after_each(
    network: &Network,
    cascade: Cascade,
    activity: Direction,
    order: &[usize],
) -> Vec<f64> {
    let mut experiment = Experiment::with_rules(&network.net, cascade, activity);
    let mut values = vec![experiment.relative_interconnectedness()];
    for &node in order {
        experiment.remove_node(node);
        values.push(experiment.relative_interconnectedness());
    }
    values
}

/// The relative interconnectedness after each group of an order is removed, from none on.
fn after_groups(network: &Network, attribute: &str, order: &[String]) -> Vec<f64> {
    let mut experiment = Experiment::with_rules(&network.net, Cascade::Activity, Direction::Any);
    let mut values = vec![1.0];
    for value in order {
        experiment.remove_group(attribute, value);
        values.push(experiment.relative_interconnectedness());
    }
    values
}

/// The largest difference from a curve of Fig. 3 at its vertices; a vertex at fraction x is
/// compared with our value at the nearest whole count of `units`.
fn worst(points: &[(f64, f64)], ours: &[f64], units: usize) -> f64 {
    points
        .iter()
        .map(|&(x, y)| {
            let count = ((x * units as f64 + 0.5).floor() as usize).min(ours.len() - 1);
            (ours[count] - y).abs()
        })
        .fold(0.0, f64::max)
}

fn means(points: &[Point]) -> Vec<f64> {
    points.iter().map(|p| p.mean).collect()
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

/// A drawn curve of four decimals can be half a unit of the last one off, and so can ours.
const DRAWN: f64 = 0.00015;

#[test]
fn the_files_are_what_the_readme_says() {
    let Some(networks) = networks() else { return };
    let rows_within = [2694, 1815, 1355];
    let repeated = [29, 38, 14];
    let interlayer = [34846, 18814, 18600];
    for (place, network) in networks.iter().enumerate() {
        let (community, list, net) = (network.community, &network.list, &network.net);
        let name = community.name;
        // Nodes are numbered 1 to N; in each file number 29 has no row.
        let nodes = list.nodes();
        assert_eq!(nodes.len(), community.nodes - 1, "{name}");
        assert_eq!(*nodes.last().unwrap(), community.nodes as i64, "{name}");
        assert!(nodes.binary_search(&29).is_err(), "{name}");
        assert_eq!(
            list.layers(),
            (1..=community.layers as i64).collect::<Vec<_>>()
        );
        assert_eq!(net.nodes(), community.nodes);
        assert_eq!(net.layers().len(), community.layers);

        // Rows within layers: no link from a node to itself, some rows given twice.
        let within: Vec<_> = list.rows.iter().filter(|r| !r.is_interlayer()).collect();
        assert_eq!(within.len(), rows_within[place], "{name}");
        assert!(within.iter().all(|r| r.from != r.to), "{name}");
        let mut distinct: Vec<(i64, i64, i64)> = within
            .iter()
            .map(|r| (r.from, r.layer_from, r.to))
            .collect();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(within.len() - distinct.len(), repeated[place], "{name}");

        // Rows between layers: each joins a node to itself, once for each ordered pair of
        // the layers it has a link in, whichever way the link leads. So their number is the
        // sum of k (k - 1) with activity in any direction: the design's reading of equation 2.
        let between = list.interlayer();
        assert_eq!(between.len(), interlayer[place], "{name}");
        assert!(between.iter().all(|r| r.from == r.to), "{name}");
        assert_eq!(net.activity(), Direction::Any);
        assert_eq!(net.interlayer_links(), between.len() as u64, "{name}");
        let active = net.active(Direction::Any);
        let mut pairs: Vec<(i64, i64, i64)> = between
            .iter()
            .map(|r| (r.from, r.layer_from, r.layer_to))
            .collect();
        pairs.sort_unstable();
        pairs.dedup();
        assert_eq!(pairs.len(), between.len(), "{name}: no pair twice");
        for (who, alpha, beta) in pairs {
            let node = net.node(who).unwrap();
            let (a, b) = (alpha as usize - 1, beta as usize - 1);
            assert!(
                active[a * net.nodes() + node] && active[b * net.nodes() + node],
                "{name}: node {who} is joined across layers {alpha} and {beta} but not active in both"
            );
        }
        // By giving or by receiving alone there would be fewer.
        let mut directed = net.clone();
        directed.set_activity(Direction::In);
        assert!(directed.interlayer_links() < between.len() as u64);
        directed.set_activity(Direction::Out);
        assert!(directed.interlayer_links() < between.len() as u64);

        // Every row between layers has one weight: the mean weight of the rows within.
        let weight = between[0].weight;
        assert!(between.iter().all(|r| r.weight == weight), "{name}");
        let mean = within.iter().map(|r| r.weight).sum::<f64>() / within.len() as f64;
        assert!(near(weight, mean, 1e-6), "{name}: {weight} and {mean}");

        // The scaled weights are in the layers the key calls items, and nowhere else.
        for layer in net.layers() {
            let scaled = layer.edges.iter().all(|e| e.weight.fract() != 0.0);
            assert_eq!(
                scaled,
                layer.attribute("unit") == Some("items"),
                "{name}: {}",
                layer.name
            );
        }
    }
}

#[test]
fn the_supporting_informations_table_one() {
    let Some(networks) = networks() else { return };
    // Mean, standard deviation, minimum, maximum and median of the number of layers
    // households receive in and give in. The table counts each node once for every layer it
    // is in (`alaska::layer_count_summary`); per node the means are lower (9.9 and 5.9 in
    // Wainwright).
    let published = [
        (
            [11.979, 3.942, 1.0, 23.0, 12.0],
            [10.730, 5.644, 1.0, 22.0, 11.0],
        ),
        (
            [14.110, 5.571, 1.0, 26.0, 15.0],
            [10.748, 7.729, 1.0, 25.0, 9.0],
        ),
        (
            [12.455, 5.851, 1.0, 25.0, 11.0],
            [9.671, 6.551, 1.0, 21.0, 9.0],
        ),
    ];
    let check = |ours: [f64; 5], theirs: [f64; 5], what: &str| {
        assert!(near(ours[0], theirs[0], 0.0006), "{what}: mean {}", ours[0]);
        assert!(near(ours[1], theirs[1], 0.0006), "{what}: sd {}", ours[1]);
        assert_eq!(ours[2..], theirs[2..], "{what}: minimum, maximum, median");
    };
    let (mut all_in, mut all_out) = (Vec::new(), Vec::new());
    for (network, (receiving, giving)) in networks.iter().zip(published) {
        let name = network.community.name;
        let counts_in = network.net.layer_counts(Direction::In);
        let counts_out = network.net.layer_counts(Direction::Out);
        check(
            alaska::layer_count_summary(&counts_in).unwrap(),
            receiving,
            &format!("{name} receiving"),
        );
        check(
            alaska::layer_count_summary(&counts_out).unwrap(),
            giving,
            &format!("{name} giving"),
        );
        all_in.extend(counts_in);
        all_out.extend(counts_out);
    }
    // The table's first row: the three communities together.
    check(
        alaska::layer_count_summary(&all_in).unwrap(),
        [12.663, 5.030, 1.0, 26.0, 13.0],
        "all receiving",
    );
    check(
        alaska::layer_count_summary(&all_out).unwrap(),
        [10.417, 6.525, 1.0, 25.0, 10.0],
        "all giving",
    );
}

#[test]
fn the_layer_key_reproduces_the_bar_charts() {
    let Some(networks) = networks() else { return };
    // SI Figs. 15 to 17: the percent of each layer's flow lost with the most productive
    // households. The bars are read from the charts to about 1.5 points, and name each layer,
    // so they check the key layer by layer as well as the rule for "most productive".
    for network in &networks {
        let community = network.community;
        let name = community.name;
        let order = network.most_productive();
        let off = |count: usize| -> (f64, f64) {
            let decline = alaska::flow_decline(&network.net, &order[..count]);
            let worst = alaska::bars(name)
                .iter()
                .map(|(label, percent)| {
                    (decline[network.layer_labeled(label).unwrap()] - percent).abs()
                })
                .fold(0.0, f64::max);
            (worst, decline.iter().sum::<f64>() / decline.len() as f64)
        };
        let (worst, mean) = off(community.removed);
        assert!(worst < 1.0, "{name}: a bar is {worst:.2} points off");
        assert!(
            near(mean, community.mean_decline, 0.6),
            "{name}: mean decline {mean:.2}"
        );
        // One household more or fewer and some bar is far off, so the count is pinned.
        assert!(off(community.removed - 1).0 > 5.0, "{name}");
        assert!(off(community.removed + 1).0 > 5.0, "{name}");
        // Giving within the layers alone is not the ranking.
        let by_giving = network.net.rank_nodes(Criterion::OutStrength).unwrap();
        let decline = alaska::flow_decline(&network.net, &by_giving[..community.removed]);
        let worst = alaska::bars(name)
            .iter()
            .map(|(label, percent)| {
                (decline[network.layer_labeled(label).unwrap()] - percent).abs()
            })
            .fold(0.0, f64::max);
        assert!(worst > 50.0, "{name}: {worst:.1}");
    }
    // The counts against a fifth of the households surveyed: 29.2, 14 and 16.8.
    let removed: Vec<usize> = networks.iter().map(|n| n.community.removed).collect();
    assert_eq!(removed, [30, 14, 16]);
}

#[test]
fn the_supporting_informations_table_three() {
    let Some(networks) = networks() else { return };
    // Relations and species ranked by the number of nodes taking part, summed over their
    // layers: the removal orders of Fig. 3.
    let relations = [
        strings(&[
            "sharing",
            "contribution",
            "cooperative",
            "helper",
            "household-share",
            "small-feast",
            "equipment-lending",
            "trading",
            "cash-sharing",
        ]),
        strings(&[
            "sharing",
            "contribution",
            "cooperative",
            "helper",
            "equipment-lending",
            "small-feast",
            "household-share",
            "cash-sharing",
            "trading",
        ]),
        strings(&[
            "sharing",
            "contribution",
            "cooperative",
            "helper",
            "equipment-lending",
            "trading",
            "cash-sharing",
        ]),
    ];
    let species = [
        strings(&[
            "bowhead", "caribou", "seal", "geese", "ducks", "smelt", "beluga",
        ]),
        strings(&[
            "bowhead", "caribou", "char", "seal", "sheep", "geese", "beluga",
        ]),
        strings(&[
            "caribou", "moose", "salmon", "geese", "ducks", "berries", "grayling", "bowhead",
            "seal", "beluga",
        ]),
    ];
    for (place, network) in networks.iter().enumerate() {
        let name = network.community.name;
        assert_eq!(
            network
                .net
                .rank_groups("relation", Criterion::NodeCount)
                .unwrap(),
            relations[place],
            "{name}"
        );
        assert_eq!(
            network
                .net
                .rank_groups("resource", Criterion::NodeCount)
                .unwrap(),
            species[place],
            "{name}"
        );
    }
}

#[test]
fn the_articles_table_one() {
    let Some(networks) = networks() else { return };
    // Pounds by relation. The article's rows, per community: cooperative harvest, helper
    // shares, sharing, trading, and the whaling relations (every bowhead and beluga layer).
    let published = [
        [112_116.0, 13_294.0, 40_646.0, 1_807.0, 132_290.0],
        [42_442.0, 10_340.0, 19_944.0, 407.0, 102_648.0],
        [23_067.0, 13_702.0, 18_955.0, 96.0, 2_276.0],
    ];
    for (network, theirs) in networks.iter().zip(published) {
        let name = network.community.name;
        let mut ours = [0.0; 5];
        for layer in network.net.layers() {
            if layer.attribute("unit") != Some("pounds") {
                continue;
            }
            let pounds: f64 = layer.edges.iter().map(|e| e.weight).sum();
            let row = if matches!(layer.attribute("resource"), Some("bowhead" | "beluga")) {
                4
            } else {
                match layer.attribute("relation").unwrap() {
                    "cooperative" => 0,
                    "helper" => 1,
                    "sharing" => 2,
                    "trading" => 3,
                    other => panic!("{name}: {other} outside the whaling layers"),
                }
            };
            ours[row] += pounds;
        }
        let ratio: Vec<f64> = ours.iter().zip(theirs).map(|(o, t)| o / t).collect();
        // Fits: sharing within 1.5%, helper shares within 5%, the whaling relations within
        // 5.5%.
        assert!(near(ratio[2], 1.0, 0.015), "{name} sharing: {}", ours[2]);
        assert!(
            near(ratio[1], 1.0, 0.05),
            "{name} helper shares: {}",
            ours[1]
        );
        assert!(near(ratio[4], 1.0, 0.055), "{name} whaling: {}", ours[4]);
        // Doesn't fit: the files hold a little over half of the table's cooperative harvest
        // (the rest would be what a hunting household keeps, which is no link), and the
        // trading rows differ both ways.
        assert!(
            (0.5..0.7).contains(&ratio[0]),
            "{name} cooperative: {}",
            ours[0]
        );
        assert!(
            (1.05..7.0).contains(&ratio[3]),
            "{name} trading: {}",
            ours[3]
        );
    }
}

#[test]
fn fig_three_groups_of_layers() {
    let Some(networks) = networks() else { return };
    // How far the relation curves' tails are from the figure: Wainwright's is the figure's;
    // in Kaktovik the figure's seventh step removes nothing and in Venetie the last two
    // leave a little, which the files don't explain. Both are under half a percent.
    let relation_tail = [DRAWN, 0.004, 0.002];
    let exact_steps = [9, 6, 5];
    for (place, network) in networks.iter().enumerate() {
        let (name, net) = (network.community.name, &network.net);
        // Species, most nodes first: the figure's curve, vertex by vertex.
        let species = net.rank_groups("resource", Criterion::NodeCount).unwrap();
        let ours = after_groups(network, "resource", &species);
        let theirs = alaska::fig3_curve(name, "resources", true);
        assert_eq!(theirs.points.len(), ours.len(), "{name}");
        assert!(
            worst(&theirs.points, &ours, species.len()) <= DRAWN,
            "{name}"
        );
        // The cash and equipment layers are no species', so something is left at the end.
        assert!(*ours.last().unwrap() > 0.001, "{name}");

        // Relations.
        let relations = net.rank_groups("relation", Criterion::NodeCount).unwrap();
        let ours = after_groups(network, "relation", &relations);
        let theirs = alaska::fig3_curve(name, "relations", true);
        assert_eq!(theirs.points.len(), ours.len(), "{name}");
        assert!(
            worst(&theirs.points, &ours, relations.len()) <= relation_tail[place],
            "{name}"
        );
        let head = exact_steps[place] + 1;
        assert!(
            worst(&theirs.points[..head], &ours, relations.len()) <= DRAWN,
            "{name}"
        );

        // The same through the curve primitive, and under each cascade: the flow rule is not
        // the article's (a relation's removal would take other layers with it).
        let steps: Vec<f64> = (0..=relations.len())
            .map(|i| i as f64 / relations.len() as f64)
            .collect();
        let curve = |cascade| {
            means(
                &net.robustness_curve_by(
                    cascade,
                    Direction::Any,
                    &Unit::Groups("relation".to_string()),
                    &Targeting::Ranked(Criterion::NodeCount),
                    &steps,
                    1,
                    &mut MersenneTwister::new(0),
                )
                .unwrap(),
            )
        };
        assert_eq!(curve(Cascade::Activity), ours, "{name}");
        assert_eq!(curve(Cascade::None), ours, "{name}");
        assert!(
            worst(&theirs.points, &curve(Cascade::Flow), relations.len()) > 0.03,
            "{name}"
        );
    }
}

#[test]
fn fig_three_categories_of_species() {
    let Some(networks) = networks() else { return };
    for network in &networks {
        let (name, net) = (network.community.name, &network.net);
        let species_of = |category: &str| -> Vec<String> {
            net.rank_groups("resource", Criterion::NodeCount)
                .unwrap()
                .into_iter()
                .filter(|s| {
                    let layers = net.layers_where("resource", s).unwrap();
                    net.layers()[layers[0]].attribute("category") == Some(category)
                })
                .collect()
        };
        let figure = |category: &str| -> Vec<f64> {
            alaska::fig3_curve(name, category, true)
                .points
                .iter()
                .map(|p| p.1)
                .collect()
        };
        let same = |ours: &[f64], theirs: &[f64]| {
            ours.len() == theirs.len() && ours.iter().zip(theirs).all(|(a, b)| near(*a, *b, DRAWN))
        };
        let terrestrial = after_groups(network, "resource", &species_of("terrestrial"));
        let marine = after_groups(network, "resource", &species_of("marine"));
        let riverine = after_groups(network, "resource", &species_of("riverine"));
        assert!(same(&terrestrial, &figure("terrestrial")), "{name}");

        // Layer 2 alone, and layer 2 with the marine species: what the figure's odd curves are.
        let mut experiment = Experiment::with_rules(net, Cascade::Activity, Direction::Any);
        experiment.remove_layer(1);
        let layer_two = experiment.relative_interconnectedness();
        match name {
            "Venetie" => {
                assert!(same(&marine, &figure("marine")), "{name}");
                assert!(same(&riverine, &figure("riverine")), "{name}");
            }
            "Kaktovik" => {
                assert!(same(&marine, &figure("marine")), "{name}");
                // One river species, char. The figure's curve is not its removal (0.7255): it
                // is level at what removing layer 2 alone leaves.
                assert!(near(riverine[1], 0.7255, DRAWN));
                assert_eq!(figure("riverine").len(), 3);
                assert!(near(layer_two, figure("riverine")[1], DRAWN), "{name}");
                assert!(near(layer_two, figure("riverine")[2], DRAWN), "{name}");
            }
            "Wainwright" => {
                // One river species, smelt (0.8157 without it); the figure again shows layer 2.
                assert!(near(riverine[1], 0.8157, DRAWN));
                assert!(near(layer_two, figure("riverine")[1], DRAWN), "{name}");
                // The figure's marine curve ends where ours does but takes layer 2 (a beluga
                // layer) out with bowhead, in the first step.
                let theirs = figure("marine");
                assert!(near(*marine.last().unwrap(), theirs[3], DRAWN));
                assert!(!near(marine[1], theirs[1], 0.05));
                experiment.remove_group("resource", "bowhead");
                assert!(near(
                    experiment.relative_interconnectedness(),
                    theirs[1],
                    DRAWN
                ));
                experiment.remove_group("resource", "seal");
                assert!(near(
                    experiment.relative_interconnectedness(),
                    theirs[2],
                    DRAWN
                ));
            }
            other => panic!("{other}"),
        }
    }
}

#[test]
fn fig_three_targeted_households_and_the_grid_of_rules() {
    let Some(networks) = networks() else { return };
    for network in &networks {
        let (name, net) = (network.community.name, &network.net);
        let n = net.nodes();
        let theirs = alaska::fig3_curve(name, "households", true);
        // The rule that is the figure's: the nodes from the most productive down (out-strength
        // over every row of the file), each taking only its own place in its layers, with the
        // fraction counted over all nodes.
        let ours = after_each(
            network,
            Cascade::None,
            Direction::Any,
            &network.most_productive(),
        );
        assert!(worst(&theirs.points, &ours, n) <= DRAWN, "{name}");

        // The grid: five rankings, three cascades, three activity directions, and the
        // fraction over all nodes or over the surveyed households only.
        let households = network.food_receivers();
        let orders = [
            network.most_productive(),
            net.rank_nodes(Criterion::LayerCount).unwrap(),
            net.rank_nodes(Criterion::OutStrength).unwrap(),
            net.rank_nodes(Criterion::TotalStrength).unwrap(),
            net.rank_nodes(Criterion::Degree).unwrap(),
        ];
        let mut differences = Vec::new();
        for (ranking, order) in orders.iter().enumerate() {
            for cascade in [Cascade::None, Cascade::Activity, Cascade::Flow] {
                for activity in Direction::ALL {
                    let all = after_each(network, cascade, activity, order);
                    differences.push((
                        worst(&theirs.points, &all, n),
                        ranking,
                        cascade,
                        activity,
                        true,
                    ));
                    let among: Vec<usize> = order
                        .iter()
                        .copied()
                        .filter(|node| households.contains(node))
                        .collect();
                    let some = after_each(network, cascade, activity, &among);
                    differences.push((
                        worst(&theirs.points, &some, households.len()),
                        ranking,
                        cascade,
                        activity,
                        false,
                    ));
                }
            }
        }
        assert_eq!(differences.len(), 90);
        differences.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        // One combination is the figure. The next is the same but for ranking by layer count,
        // and is a few thousandths off. Whatever else comes within the 0.03 a plot can be
        // read to (two to four of the ninety) has the cascade "none" and counts the fraction
        // over all nodes: no other cascade and no household-only axis comes close.
        assert_eq!(differences[0].1, 0, "{name}: the best ranking");
        assert!(
            differences[0].0 <= DRAWN && differences[1].0 > 0.003,
            "{name}"
        );
        assert_eq!(
            (
                differences[1].1,
                differences[1].2,
                differences[1].3,
                differences[1].4
            ),
            (1, Cascade::None, Direction::Any, true),
            "{name}"
        );
        let close: Vec<_> = differences.iter().filter(|d| d.0 <= 0.03).collect();
        assert!((2..=4).contains(&close.len()), "{name}: {}", close.len());
        for difference in close {
            assert_eq!(
                (difference.2, difference.4),
                (Cascade::None, true),
                "{name}: ranking {}",
                difference.1
            );
        }
    }
}

#[test]
fn fig_three_random_curves() {
    let Some(networks) = networks() else { return };
    let runs = 200;
    for network in &networks {
        let (name, net) = (network.community.name, &network.net);
        let n = net.nodes();
        let steps: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
        let households = |cascade| {
            net.robustness_curve_by(
                cascade,
                Direction::Any,
                &Unit::Nodes,
                &Targeting::Random,
                &steps,
                runs,
                &mut MersenneTwister::new(2016),
            )
            .unwrap()
        };
        // Random household loss is a straight line in the figure. Under "none" it is one here
        // too; under "activity" a household also loses a layer when its partners there are
        // gone, and the curve sags well below the figure's.
        let straight = |curve: &[Point]| -> f64 {
            let values = means(curve);
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            let total: f64 = values.iter().map(|v| (v - mean) * (v - mean)).sum();
            let residual: f64 = values
                .iter()
                .zip(&steps)
                .map(|(v, x)| (v - (1.0 - x)) * (v - (1.0 - x)))
                .sum();
            1.0 - residual / total
        };
        let theirs = alaska::fig3_curve(name, "households", false);
        let none = households(Cascade::None);
        assert!(straight(&none) > 0.999, "{name}: {}", straight(&none));
        assert!(worst(&theirs.points, &means(&none), n) < 0.03, "{name}");
        let activity = households(Cascade::Activity);
        assert!(straight(&activity) < 0.9, "{name}");
        assert!(worst(&theirs.points, &means(&activity), n) > 0.15, "{name}");

        // Random relations and species: the figure's mean of 100 runs against ours, within
        // 0.03 and two of its standard errors.
        let targeted_households = after_each(
            network,
            Cascade::None,
            Direction::Any,
            &network.most_productive(),
        );
        let mut random = Vec::new();
        for (unit, attribute) in [("relations", "relation"), ("resources", "resource")] {
            let groups = net.groups(attribute).unwrap().len();
            let fractions: Vec<f64> = (0..=groups).map(|i| i as f64 / groups as f64).collect();
            let ours = net
                .robustness_curve_by(
                    Cascade::Activity,
                    Direction::Any,
                    &Unit::Groups(attribute.to_string()),
                    &Targeting::Random,
                    &fractions,
                    runs,
                    &mut MersenneTwister::new(2016),
                )
                .unwrap();
            let theirs = alaska::fig3_curve(name, unit, false);
            assert_eq!(theirs.points.len(), ours.len(), "{name} {unit}");
            for (point, (_, y)) in ours.iter().zip(&theirs.points) {
                let allowed = 0.03 + 2.0 * point.sd / 10.0;
                assert!(
                    near(point.mean, *y, allowed),
                    "{name} {unit} at {}: {} and {y}",
                    point.fraction,
                    point.mean
                );
            }
            // Every targeted curve lies on or below its random counterpart.
            let order = net.rank_groups(attribute, Criterion::NodeCount).unwrap();
            let targeted = after_groups(network, attribute, &order);
            for (t, r) in targeted.iter().zip(&ours) {
                assert!(*t <= r.mean + 1e-9, "{name} {unit}");
            }
            random.push((fractions, means(&ours), targeted));
        }
        for (count, value) in targeted_households.iter().enumerate() {
            assert!(*value <= none[count].mean + 0.02, "{name} at {count}");
        }
        // Random loss of relations and of species nearly coincide, as in the figure.
        let at = |curve: &(Vec<f64>, Vec<f64>, Vec<f64>), x: f64| -> f64 {
            let after = curve.0.iter().position(|f| *f >= x).unwrap().max(1);
            let (x0, x1) = (curve.0[after - 1], curve.0[after]);
            curve.1[after - 1] + (curve.1[after] - curve.1[after - 1]) * (x - x0) / (x1 - x0)
        };
        for tenth in 1..10 {
            let x = f64::from(tenth) / 10.0;
            assert!(
                near(at(&random[0], x), at(&random[1], x), 0.05),
                "{name} at {x}: {} and {}",
                at(&random[0], x),
                at(&random[1], x)
            );
        }
        // Key households and key relations cut deeper than key species at the same fraction.
        let species = &random[1];
        for (place, fraction) in species.0.iter().enumerate().skip(1) {
            if *fraction >= 1.0 {
                break;
            }
            let nodes = (fraction * n as f64 + 0.5).floor() as usize;
            let relations = ((fraction * (random[0].0.len() - 1) as f64) + 0.5).floor() as usize;
            assert!(
                targeted_households[nodes] <= species.2[place] + 1e-9,
                "{name}: households at {fraction}"
            );
            assert!(
                random[0].2[relations] <= species.2[place] + 1e-9,
                "{name}: relations at {fraction}"
            );
        }
    }
}

#[test]
fn the_numbers_in_the_articles_text() {
    let Some(networks) = networks() else { return };
    // Reductions of interconnectedness in percent: a fifth of the households (of all nodes,
    // as the figure counts them), two of the relations, two of the species. The text's
    // numbers are rounded; they are held to within 5 points, and where the figure and the
    // text disagree the figure's number is ours.
    let text = [(66.0, 80.0, 65.0), (80.0, 80.0, 62.0), (80.0, 80.0, 54.0)];
    let ours_recorded = [(55.7, 78.0, 64.7), (79.1, 77.9, 61.9), (81.0, 84.5, 53.7)];
    for (place, network) in networks.iter().enumerate() {
        let (name, net) = (network.community.name, &network.net);
        let n = net.nodes();
        let households = after_each(
            network,
            Cascade::None,
            Direction::Any,
            &network.most_productive(),
        );
        let fifth = (0.2 * n as f64 + 0.5).floor() as usize;
        let relations = net.rank_groups("relation", Criterion::NodeCount).unwrap();
        let species = net.rank_groups("resource", Criterion::NodeCount).unwrap();
        let ours = (
            100.0 * (1.0 - households[fifth]),
            100.0 * (1.0 - after_groups(network, "relation", &relations)[2]),
            100.0 * (1.0 - after_groups(network, "resource", &species)[2]),
        );
        let recorded = ours_recorded[place];
        assert!(
            near(ours.0, recorded.0, 0.06),
            "{name}: households {}",
            ours.0
        );
        assert!(
            near(ours.1, recorded.1, 0.06),
            "{name}: relations {}",
            ours.1
        );
        assert!(near(ours.2, recorded.2, 0.06), "{name}: species {}", ours.2);
        assert!(near(ours.1, text[place].1, 5.0), "{name}: relations");
        assert!(near(ours.2, text[place].2, 1.0), "{name}: species");
        if name == "Wainwright" {
            // The text says 66%; the figure's own curve, which ours is, says 56%.
            assert!(!near(ours.0, text[place].0, 5.0));
        } else {
            assert!(near(ours.0, text[place].0, 5.0), "{name}: households");
        }
    }
}
