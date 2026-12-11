//! Prints the numbers of the Baggio et al. (2016) replication report
//! from the three Alaska edge files.
//!
//! ```text
//! cargo run --release -p multiplex --example alaska -- FOLDER [RUNS]
//! ```
//!
//! FOLDER holds `Wainwright.edges`, `Kaktovi.edges` and `Venetie.edges` of
//! `github.com/manlius/Alaska` (GPL v3; not in this repository); without it, the folder the
//! environment variable `LOGOS_ALASKA_DATA` names. RUNS is the number of random realizations
//! (1,000 unless given).

use multiplex::alaska::{self, Network};
use multiplex::{
    Cascade, Criterion, Direction, Experiment, MersenneTwister, Targeting, Unit,
};

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args
        .next()
        .map(std::path::PathBuf::from)
        .or_else(alaska::folder);
    let Some(folder) = folder else {
        eprintln!(
            "usage: alaska FOLDER [RUNS], or set {}",
            alaska::ENVIRONMENT
        );
        std::process::exit(2);
    };
    let runs: usize = args.next().map_or(1000, |r| r.parse().expect("RUNS"));
    for community in &alaska::COMMUNITIES {
        let network = match community.load(&folder) {
            Ok(network) => network,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        };
        println!("\n==== {} ====", community.name);
        files(&network);
        table_one_si(&network);
        bars(&network);
        pounds(&network);
        rankings(&network);
        layer_curves(&network, runs);
        household_curves(&network, runs);
    }
}

/// The relative interconnectedness after each removal of an order, from none to all.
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

/// The largest difference from a curve of Fig. 3 at its vertices, where a vertex at fraction x
/// is compared with our value at the nearest whole count of `units`.
fn worst(points: &[(f64, f64)], ours: &[f64], units: usize) -> (f64, f64) {
    let mut worst = (0.0, 0.0);
    for &(x, y) in points {
        let count = ((x * units as f64 + 0.5).floor() as usize).min(ours.len() - 1);
        let difference = (ours[count] - y).abs();
        if difference > worst.0 {
            worst = (difference, x);
        }
    }
    worst
}

fn files(network: &Network) {
    let (list, net) = (&network.list, &network.net);
    let between = list.interlayer();
    let within = list.rows.len() - between.len();
    println!("-- the file");
    println!(
        "rows {} (within layers {}, between layers {}); node numbers {} with links of 1..{}; layers {}",
        list.rows.len(),
        within,
        between.len(),
        list.nodes().len(),
        network.community.nodes,
        list.layers().len()
    );
    let absent: Vec<i64> = (1..=network.community.nodes as i64)
        .filter(|n| list.nodes().binary_search(n).is_err())
        .collect();
    println!("node numbers without a row: {absent:?}");
    let own = between.iter().filter(|r| r.from == r.to).count();
    let mut weights: Vec<f64> = between.iter().map(|r| r.weight).collect();
    weights.dedup();
    println!(
        "rows between layers that join a node to itself: {own} of {}; their weights: {weights:?}",
        between.len()
    );
    let mut net = net.clone();
    for direction in [Direction::Any, Direction::In, Direction::Out] {
        net.set_activity(direction);
        println!(
            "sum of k(k-1), activity {:>3}: {:>6}   interconnectedness {:.6}",
            direction.word(),
            net.interlayer_links(),
            net.interconnectedness()
        );
    }
    let self_links: usize = net
        .layers()
        .iter()
        .map(|l| l.edges.iter().filter(|e| e.from == e.to).count())
        .sum();
    let mut seen = std::collections::BTreeSet::new();
    let mut repeated = 0;
    for row in list.rows.iter().filter(|r| !r.is_interlayer()) {
        if !seen.insert((row.from, row.layer_from, row.to)) {
            repeated += 1;
        }
    }
    println!(
        "links from a node to itself: {self_links}; repeated rows (same ends and layer): {repeated}"
    );
    // What the interlayer weight is: the mean weight of the rows within layers?
    let total: f64 = list
        .rows
        .iter()
        .filter(|r| !r.is_interlayer())
        .map(|r| r.weight)
        .sum();
    println!(
        "mean weight of the rows within layers: {:.7}",
        total / within as f64
    );
    println!(
        "food receivers {}; surveyed households {}",
        network.food_receivers().len(),
        network.community.surveyed
    );
}

fn table_one_si(network: &Network) {
    println!("-- SI Table 1 (each node counted once per layer it is in): mean sd min max median");
    for (name, direction) in [("receiving", Direction::In), ("giving", Direction::Out)] {
        let counts = network.net.layer_counts(direction);
        let [mean, sd, min, max, median] = alaska::layer_count_summary(&counts).unwrap();
        let active: Vec<f64> = counts
            .iter()
            .filter(|&&k| k > 0)
            .map(|&k| k as f64)
            .collect();
        let plain = active.iter().sum::<f64>() / active.len() as f64;
        println!(
            "{name:>9}: {mean:.3} {sd:.3} {min} {max} {median}   (per node, over the {} nodes that do: mean {plain:.3})",
            active.len()
        );
    }
}

fn bars(network: &Network) {
    let net = &network.net;
    let top = &network.most_productive()[..network.community.removed];
    let decline = alaska::flow_decline(net, top);
    let mut squares = 0.0;
    let mut worst: (f64, String) = (0.0, String::new());
    let chart = alaska::bars(network.community.name);
    for (label, percent) in &chart {
        let layer = network.layer_labeled(label).expect("a labeled layer");
        let difference = decline[layer] - percent;
        squares += difference * difference;
        if difference.abs() > worst.0 {
            worst = (difference.abs(), label.clone());
        }
    }
    println!(
        "-- SI bar chart: top {} by out-strength over all rows: rms {:.2}, worst {:.2} ({}), mean decline {:.2} (caption {})",
        top.len(),
        (squares / chart.len() as f64).sqrt(),
        worst.0,
        worst.1,
        decline.iter().sum::<f64>() / decline.len() as f64,
        network.community.mean_decline
    );
    // The same for the neighboring counts, and for ranking by layer count alone.
    for count in [network.community.removed - 1, network.community.removed + 1] {
        let decline = alaska::flow_decline(net, &network.most_productive()[..count]);
        let worst = chart
            .iter()
            .map(|(label, percent)| {
                (decline[network.layer_labeled(label).unwrap()] - percent).abs()
            })
            .fold(0.0, f64::max);
        println!("   top {count}: worst {worst:.2}");
    }
    let by_layers = net.rank_nodes(Criterion::LayerCount).unwrap();
    let decline = alaska::flow_decline(net, &by_layers[..network.community.removed]);
    let worst = chart
        .iter()
        .map(|(label, percent)| (decline[network.layer_labeled(label).unwrap()] - percent).abs())
        .fold(0.0, f64::max);
    println!(
        "   top {} by layer count, ties by who: worst {worst:.2}",
        network.community.removed
    );
    let by_giving = net.rank_nodes(Criterion::OutStrength).unwrap();
    let decline = alaska::flow_decline(net, &by_giving[..network.community.removed]);
    let worst = chart
        .iter()
        .map(|(label, percent)| (decline[network.layer_labeled(label).unwrap()] - percent).abs())
        .fold(0.0, f64::max);
    println!(
        "   top {} by out-strength within layers: worst {worst:.2}",
        network.community.removed
    );
    println!(
        "   20% of the surveyed households: {:.1}; of the food receivers: {:.1}",
        0.2 * network.community.surveyed as f64,
        0.2 * network.food_receivers().len() as f64
    );
    // Units: the layers with scaled weights are the contribution, cash and equipment layers.
    let mismatched: Vec<&str> = net
        .layers()
        .iter()
        .filter(|l| {
            let scaled = l.edges.iter().all(|e| e.weight.fract() != 0.0);
            scaled != (l.attribute("unit") == Some("items"))
        })
        .map(|l| l.name.as_str())
        .collect();
    println!(
        "   layers whose weights don't fit their unit (whole pounds, scaled items): {mismatched:?}"
    );
}

fn pounds(network: &Network) {
    let net = &network.net;
    println!("-- pounds by relation (article Table 1); whales are bowhead and beluga");
    let mut rows: Vec<(String, f64)> = Vec::new();
    let mut whaling = 0.0;
    for (l, layer) in net.layers().iter().enumerate() {
        if layer.attribute("unit") != Some("pounds") {
            continue;
        }
        let weight: f64 = layer.edges.iter().map(|e| e.weight).sum();
        let _ = l;
        if matches!(layer.attribute("resource"), Some("bowhead" | "beluga")) {
            whaling += weight;
            continue;
        }
        let relation = layer.attribute("relation").unwrap().to_string();
        match rows.iter_mut().find(|(r, _)| *r == relation) {
            Some(row) => row.1 += weight,
            None => rows.push((relation, weight)),
        }
    }
    let mut total = whaling;
    for (relation, weight) in &rows {
        println!("{relation:>16}: {weight:>10.0}");
        total += weight;
    }
    println!("{:>16}: {whaling:>10.0}", "social whaling");
    println!("{:>16}: {total:>10.0}", "all food layers");
}

fn rankings(network: &Network) {
    let net = &network.net;
    println!("-- SI Table 3: groups by node count");
    for attribute in ["relation", "resource", "category"] {
        let order = net.rank_groups(attribute, Criterion::NodeCount).unwrap();
        let counts: Vec<String> = order
            .iter()
            .map(|value| {
                let layers = net.layers_where(attribute, value).unwrap();
                let nodes: usize = layers
                    .iter()
                    .map(|&l| {
                        net.degrees(l, Direction::Any)
                            .iter()
                            .filter(|&&d| d > 0)
                            .count()
                    })
                    .sum();
                format!("{value} {nodes}")
            })
            .collect();
        println!("{attribute:>9}: {}", counts.join(", "));
    }
}

fn layer_curves(network: &Network, runs: usize) {
    let net = &network.net;
    let name = network.community.name;
    println!("-- Fig. 3, groups of layers (every cascade but \"flow\" gives the same)");
    for (unit, attribute) in [("relations", "relation"), ("resources", "resource")] {
        let groups = net.groups(attribute).unwrap().len();
        let steps: Vec<f64> = (0..=groups).map(|i| i as f64 / groups as f64).collect();
        for cascade in [Cascade::Activity, Cascade::Flow] {
            let ours = net
                .robustness_curve_by(
                    cascade,
                    Direction::Any,
                    &Unit::Groups(attribute.to_string()),
                    &Targeting::Ranked(Criterion::NodeCount),
                    &steps,
                    1,
                    &mut MersenneTwister::new(0),
                )
                .unwrap();
            let theirs = alaska::fig3_curve(name, unit, true);
            let values: Vec<f64> = ours.iter().map(|p| p.mean).collect();
            let (difference, at) = worst(&theirs.points, &values, groups);
            println!(
                "{unit} targeted by node count, {}: worst {difference:.4} at {at:.3}",
                cascade.word()
            );
            if cascade == Cascade::Activity {
                println!("   ours   {}", row(&values));
                println!(
                    "   figure {}",
                    row(&theirs.points.iter().map(|p| p.1).collect::<Vec<_>>())
                );
            }
        }
        let ours = net
            .robustness_curve_by(
                Cascade::Activity,
                Direction::Any,
                &Unit::Groups(attribute.to_string()),
                &Targeting::Random,
                &steps,
                runs,
                &mut MersenneTwister::new(2016),
            )
            .unwrap();
        let theirs = alaska::fig3_curve(name, unit, false);
        let values: Vec<f64> = ours.iter().map(|p| p.mean).collect();
        let (difference, at) = worst(&theirs.points, &values, groups);
        let largest_error = ours
            .iter()
            .map(|p| p.sd / (runs as f64).sqrt())
            .fold(0.0, f64::max);
        println!(
            "{unit} random, {runs} runs: worst {difference:.4} at {at:.3} (largest standard error {largest_error:.4}; theirs is a mean of 100 runs)"
        );
        println!("   ours   {}", row(&values));
        println!(
            "   figure {}",
            row(&theirs.points.iter().map(|p| p.1).collect::<Vec<_>>())
        );
    }
    for category in ["terrestrial", "marine", "riverine"] {
        // The species of the category, most nodes first.
        let all = net.rank_groups("resource", Criterion::NodeCount).unwrap();
        let species: Vec<String> = all
            .into_iter()
            .filter(|s| {
                let layers = net.layers_where("resource", s).unwrap();
                net.layers()[layers[0]].attribute("category") == Some(category)
            })
            .collect();
        let mut experiment = Experiment::with_rules(net, Cascade::Activity, Direction::Any);
        let mut values = vec![1.0];
        for s in &species {
            experiment.remove_group("resource", s);
            values.push(experiment.relative_interconnectedness());
        }
        let theirs = alaska::fig3_curve(name, category, true);
        println!("{category} {species:?}");
        println!("   ours   {}", row(&values));
        println!(
            "   figure {}",
            row(&theirs.points.iter().map(|p| p.1).collect::<Vec<_>>())
        );
        println!(
            "   figure's fractions {}",
            row(&theirs.points.iter().map(|p| p.0).collect::<Vec<_>>())
        );
    }
    // What the odd category curves equal.
    let mut experiment = Experiment::with_rules(net, Cascade::Activity, Direction::Any);
    experiment.remove_layer(1);
    println!(
        "layer 2 ({}) removed alone: {:.4}",
        net.layers()[1].name,
        experiment.relative_interconnectedness()
    );
    experiment.remove_group("resource", "bowhead");
    let with_bowhead = experiment.relative_interconnectedness();
    experiment.remove_group("resource", "seal");
    println!(
        "layer 2 and bowhead: {with_bowhead:.4}; and seal: {:.4}",
        experiment.relative_interconnectedness()
    );
}

fn household_curves(network: &Network, runs: usize) {
    let net = &network.net;
    let name = network.community.name;
    let n = net.nodes();
    println!(
        "-- Fig. 3, households: the grid of rules (worst difference from the figure's vertices)"
    );
    let targeted = alaska::fig3_curve(name, "households", true);
    let households = network.food_receivers();
    let orders: Vec<(&str, Vec<usize>)> = vec![
        ("out-strength over all rows", network.most_productive()),
        (
            "layer count",
            net.rank_nodes(Criterion::LayerCount).unwrap(),
        ),
        (
            "out-strength",
            net.rank_nodes(Criterion::OutStrength).unwrap(),
        ),
        (
            "total strength",
            net.rank_nodes(Criterion::TotalStrength).unwrap(),
        ),
        ("degree", net.rank_nodes(Criterion::Degree).unwrap()),
    ];
    let mut results: Vec<(f64, String)> = Vec::new();
    for (order_name, order) in &orders {
        for cascade in [Cascade::None, Cascade::Activity, Cascade::Flow] {
            for activity in [Direction::Any, Direction::In, Direction::Out] {
                // The x axis as a share of all nodes, or of the surveyed households only (the
                // order then keeps to them).
                for (axis, units, candidates) in [
                    ("all nodes", n, None),
                    ("households", households.len(), Some(&households)),
                ] {
                    let order: Vec<usize> = match candidates {
                        None => order.clone(),
                        Some(set) => order.iter().copied().filter(|i| set.contains(i)).collect(),
                    };
                    let values = after_each(network, cascade, activity, &order);
                    let (difference, at) = worst(&targeted.points, &values, units);
                    results.push((
                        difference,
                        format!(
                            "{order_name:>26} | {:>8} | {:>3} | x: {axis:>10} | worst {difference:.4} at {at:.3}",
                            cascade.word(),
                            activity.word()
                        ),
                    ));
                }
            }
        }
    }
    results.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    for (_, line) in results.iter().take(12) {
        println!("{line}");
    }
    println!(
        "   ... {} combinations; the worst: {}",
        results.len(),
        results.last().unwrap().1
    );
    println!("   the five rankings under \"none\", any direction, over all nodes:");
    for (_, line) in &results {
        if line.contains("|     none | any | x:  all nodes") {
            println!("{line}");
        }
    }
    let axis = results
        .iter()
        .find(|r| r.1.contains("x: households"))
        .expect("a household axis");
    println!("   the best with the household axis: {}", axis.1);
    let fits = results.iter().filter(|r| r.0 <= 0.03).count();
    println!("   within 0.03 of every vertex: {fits} combinations");

    // The values at the fractions the article's text names.
    let best = after_each(
        network,
        Cascade::None,
        Direction::Any,
        &network.most_productive(),
    );
    for share in [0.2 * network.community.surveyed as f64 / n as f64, 0.2] {
        let count = (share * n as f64 + 0.5).floor() as usize;
        println!(
            "   best rule at {count} nodes ({:.1}% of all nodes): relative I {:.4}, a reduction of {:.1}%",
            100.0 * count as f64 / n as f64,
            best[count],
            100.0 * (1.0 - best[count])
        );
    }
    println!(
        "   at the {} of the bar chart: {:.4}",
        network.community.removed, best[network.community.removed]
    );

    // Random household loss.
    let random = alaska::fig3_curve(name, "households", false);
    let steps: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
    for cascade in [Cascade::None, Cascade::Activity, Cascade::Flow] {
        let ours = net
            .robustness_curve_by(
                cascade,
                Direction::Any,
                &Unit::Nodes,
                &Targeting::Random,
                &steps,
                runs,
                &mut MersenneTwister::new(2016),
            )
            .unwrap();
        let values: Vec<f64> = ours.iter().map(|p| p.mean).collect();
        let (difference, at) = worst(&random.points, &values, n);
        // How straight: R squared of the mean curve against the line 1 - x.
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let total: f64 = values.iter().map(|v| (v - mean) * (v - mean)).sum();
        let residual: f64 = values
            .iter()
            .zip(&steps)
            .map(|(v, x)| (v - (1.0 - x)) * (v - (1.0 - x)))
            .sum();
        println!(
            "random households, {:>8}, {runs} runs: worst {difference:.4} at {at:.3}; R squared against 1 - x: {:.5}; at 20%: {:.4}, at 50%: {:.4}",
            cascade.word(),
            1.0 - residual / total,
            values[(0.2 * n as f64 + 0.5) as usize],
            values[(0.5 * n as f64 + 0.5) as usize]
        );
    }
    let figure_at = |x: f64| -> f64 {
        // The figure's own value at a fraction, between its two nearest vertices.
        let points = &random.points;
        let after = points
            .iter()
            .position(|p| p.0 >= x)
            .unwrap_or(points.len() - 1)
            .max(1);
        let (a, b) = (points[after - 1], points[after]);
        a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
    };
    println!(
        "   the figure's random curve at 20%: {:.4}, at 50%: {:.4}",
        figure_at(0.2),
        figure_at(0.5)
    );
}

fn row(values: &[f64]) -> String {
    values
        .iter()
        .map(|v| format!("{v:.4}"))
        .collect::<Vec<_>>()
        .join(" ")
}
