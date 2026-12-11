//! The measures on a small network worked out by hand: four households (who 10, 20, 30 and
//! 40), two directed sharing layers and an undirected kin layer.
//!
//! ```text
//! caribou-sharing   10 -> 20 (5)   10 -> 30 (3)   20 -> 30 (2)
//! moose-sharing     10 -> 20 (4)   30 -> 10 (1)
//! kin               20 -- 40 (1)
//! ```

use multiplex::{Direction, Edge, Error, Layer, Method, Multiplex};

use Direction::{Any, In, Out};

fn edge(from: usize, to: usize, weight: f64) -> Edge {
    Edge { from, to, weight }
}

fn households() -> Multiplex {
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

fn per_node<T>(net: &Multiplex, measure: impl Fn(usize) -> T) -> Vec<T> {
    (0..net.nodes()).map(measure).collect()
}

#[test]
fn context_layers_and_groups() {
    let net = households();
    assert_eq!(net.nodes(), 4);
    assert_eq!(net.who(), [10, 20, 30, 40]);
    assert_eq!(net.node(30), Ok(2));
    assert_eq!(net.node(25), Err(Error::UnknownNode(25)));
    assert_eq!(
        net.layer_names(),
        ["caribou-sharing", "moose-sharing", "kin"]
    );
    assert_eq!(net.layer("kin"), Ok(2));
    assert_eq!(
        net.layer("trade"),
        Err(Error::UnknownLayer("trade".to_string()))
    );
    assert_eq!(net.groups("relation").unwrap(), ["kin", "sharing"]);
    assert_eq!(net.groups("resource").unwrap(), ["caribou", "moose"]);
    assert_eq!(net.layers_where("relation", "sharing").unwrap(), [0, 1]);
    assert_eq!(net.layers_where("resource", "moose").unwrap(), [1]);
    assert_eq!(net.layers_where("resource", "seal").unwrap(), [0usize; 0]);
    assert_eq!(
        net.groups("role"),
        Err(Error::UnknownAttribute("role".to_string()))
    );
    assert!(net.layers_where("role", "produce").is_err());
    let info = net.info();
    assert_eq!(info[0], ("nodes".to_string(), "4".to_string()));
    assert_eq!(info[1], ("layers".to_string(), "3".to_string()));
    assert_eq!(info[2], ("activity".to_string(), "any".to_string()));
    assert_eq!(
        info[3],
        (
            "correlation-method".to_string(),
            "pearson-on-ranks".to_string()
        )
    );
    assert_eq!(info[4], ("cascade".to_string(), "activity".to_string()));
}

#[test]
fn attributes_are_replaced_and_a_repeated_name_keeps_its_last_value() {
    let mut net = households();
    net.set_layer_attributes(2, &[("relation", "kin"), ("relation", "marriage")]);
    assert_eq!(net.layers()[2].attribute("relation"), Some("marriage"));
    net.set_layer_attributes(2, &[("category", "social")]);
    assert_eq!(net.layers()[2].attribute("relation"), None);
    assert_eq!(net.groups("relation").unwrap(), ["sharing"]);
}

#[test]
fn a_context_checks_its_nodes_layers_and_links() {
    let layer = |edges| Layer::new("a", true, edges);
    assert!(Multiplex::new(vec![2, 1], vec![]).is_err());
    assert!(Multiplex::new(vec![1, 1], vec![]).is_err());
    assert!(Multiplex::new(vec![1, 2], vec![layer(vec![]), layer(vec![])]).is_err());
    assert!(Multiplex::new(vec![1, 2], vec![layer(vec![edge(0, 2, 1.0)])]).is_err());
    assert!(Multiplex::new(vec![1, 2], vec![layer(vec![edge(0, 1, f64::NAN)])]).is_err());
    assert!(Multiplex::new(vec![1, 2], vec![layer(vec![edge(0, 1, 1.0)])]).is_ok());
    assert!(Multiplex::new(vec![], vec![]).is_ok());
}

#[test]
fn layer_counts_by_direction() {
    let net = households();
    assert_eq!(per_node(&net, |i| net.layer_count(i, Out)), [2, 2, 1, 1]);
    assert_eq!(per_node(&net, |i| net.layer_count(i, In)), [1, 3, 1, 1]);
    assert_eq!(per_node(&net, |i| net.layer_count(i, Any)), [2, 3, 2, 1]);
    for direction in Direction::ALL {
        assert_eq!(
            net.layer_counts(direction),
            per_node(&net, |i| net.layer_count(i, direction))
        );
    }
}

#[test]
fn degrees_overlapping_and_aggregate() {
    let net = households();
    assert_eq!(per_node(&net, |i| net.degree(i, Out)), [3, 2, 1, 1]);
    assert_eq!(per_node(&net, |i| net.degree(i, In)), [1, 3, 2, 1]);
    assert_eq!(per_node(&net, |i| net.degree(i, Any)), [4, 4, 3, 1]);
    assert_eq!(
        per_node(&net, |i| net.aggregate_degree(i, Out)),
        [2, 2, 1, 1]
    );
    assert_eq!(
        per_node(&net, |i| net.aggregate_degree(i, In)),
        [1, 2, 2, 1]
    );
    assert_eq!(
        per_node(&net, |i| net.aggregate_degree(i, Any)),
        [2, 3, 2, 1]
    );
    assert_eq!(net.degrees(0, Any), [2, 2, 2, 0]);
    assert_eq!(net.degrees(1, Out), [1, 0, 1, 0]);
    // An undirected link counts both ways.
    assert_eq!(net.degrees(2, Out), [0, 1, 0, 1]);
    assert_eq!(net.degrees(2, In), [0, 1, 0, 1]);
    assert_eq!(net.degrees(2, Any), [0, 1, 0, 1]);
}

#[test]
fn strengths() {
    let net = households();
    assert_eq!(net.strengths(0, Out), [8.0, 4.0, 0.0]);
    assert_eq!(net.strengths(0, In), [0.0, 1.0, 0.0]);
    assert_eq!(net.strengths(0, Any), [8.0, 5.0, 0.0]);
    assert_eq!(net.strengths(1, Any), [7.0, 4.0, 1.0]);
    assert_eq!(net.strengths(3, In), [0.0, 0.0, 1.0]);
    assert_eq!(net.strength(2, 0, In), 5.0);
    assert_eq!(net.layer_strengths(0, Out), [8.0, 2.0, 0.0, 0.0]);
    assert_eq!(net.layer_strengths(1, Out), [4.0, 0.0, 1.0, 0.0]);
    for layer in 0..3 {
        for direction in Direction::ALL {
            assert_eq!(
                net.layer_strengths(layer, direction),
                per_node(&net, |i| net.strength(i, layer, direction))
            );
        }
    }
}

#[test]
fn participation() {
    let net = households();
    // k = 2, 2, 0 over three layers: 3 (16 - 8) / (2 * 16).
    assert_eq!(net.participation(0, Any), 0.75);
    // k = 2, 1, 1: 3 (16 - 6) / (2 * 16).
    assert_eq!(net.participation(1, Any), 0.9375);
    // All in one layer.
    assert_eq!(net.participation(3, Any), 0.0);
    // Node 30 gives in one layer only.
    assert_eq!(net.participation(2, Out), 0.0);
    // s = 8, 5, 0: 3 (169 - 89) / (2 * 169).
    assert_eq!(net.weighted_participation(0, Any), 240.0 / 338.0);
    assert_eq!(net.weighted_participation(3, Any), 0.0);
    // No links at all, and one layer.
    let lonely = Multiplex::new(vec![1, 2], vec![Layer::new("a", true, vec![])]).unwrap();
    assert_eq!(lonely.participation(0, Any), 0.0);
    let one = Multiplex::new(
        vec![1, 2],
        vec![Layer::new("a", true, vec![edge(0, 1, 1.0)])],
    )
    .unwrap();
    assert_eq!(one.participation(0, Any), 0.0);
}

#[test]
fn diversity_indices() {
    // Worked by hand (Shannon 1948; Magurran 2004, *Measuring Biological Diversity*, ch. 4;
    // Pielou 1966). Abundances 50, 30 and 20 give p = 0.5, 0.3, 0.2 and
    // H = 0.5 ln 2 + 0.3 ln(10/3) + 0.2 ln 5 = 0.346574 + 0.361192 + 0.321888 = 1.029653,
    // Simpson (Gini-Simpson) = 1 - (0.25 + 0.09 + 0.04) = 0.62, and Pielou J = H / ln 3 =
    // 1.029653 / 1.098612 = 0.937231.
    let abundances = [50.0, 30.0, 20.0];
    assert!((multiplex::shannon_diversity(&abundances) - 1.0296530141).abs() < 1e-9);
    assert!((multiplex::simpson_diversity(&abundances) - 0.62).abs() < 1e-12);
    assert!((multiplex::evenness(&abundances) - 0.9372305632).abs() < 1e-9);
    // A perfectly even sample has H = ln 4 and J = 1; one category has none of either.
    let even = [1.0, 1.0, 1.0, 1.0];
    assert!((multiplex::shannon_diversity(&even) - 4.0_f64.ln()).abs() < 1e-12);
    assert!((multiplex::evenness(&even) - 1.0).abs() < 1e-12);
    assert_eq!(multiplex::shannon_diversity(&[5.0]), 0.0);
    assert_eq!(multiplex::simpson_diversity(&[5.0]), 0.0);
    assert_eq!(multiplex::evenness(&[5.0]), 0.0);
    for bad in [[-1.0, 2.0], [f64::NAN, 1.0], [f64::INFINITY, 1.0]] {
        assert!(multiplex::shannon_diversity(&bad).is_nan());
        assert!(multiplex::simpson_diversity(&bad).is_nan());
        assert!(multiplex::evenness(&bad).is_nan());
    }

    let net = households();
    assert_eq!(
        net.shannon_diversity(1, Any),
        multiplex::shannon_diversity(&[2.0, 1.0, 1.0])
    );
    assert_eq!(net.simpson_diversity(1, Any), 0.625);
    // Node 1 has [2, 1, 1] links per layer: J = H / ln 3, and
    // H = -(0.5 ln 0.5 + 2 * 0.25 ln 0.25) = 0.5 ln 2 + ln 2 = 1.5 ln 2 = 1.039721, so
    // J = 1.039721 / 1.098612 = 0.946395.
    assert!((net.evenness(1, Any) - 0.946395).abs() < 1e-6);
    assert_eq!(multiplex::evenness(&[4.0, 0.0, 0.0]), 0.0);
    assert_eq!(multiplex::shannon_diversity(&[]), 0.0);
    assert!(multiplex::simpson_diversity(&[-1.0, 2.0]).is_nan());
}

#[test]
fn overlaps() {
    let net = households();
    assert_eq!(net.pair_overlap(0, 1), 2);
    assert_eq!(net.pair_overlap(1, 0), 2);
    // 10 -> 30 in one layer and 30 -> 10 in the other: linked in both.
    assert_eq!(net.pair_overlap(0, 2), 2);
    assert_eq!(net.pair_overlap(1, 2), 1);
    assert_eq!(net.pair_overlap(1, 3), 1);
    assert_eq!(net.pair_overlap(0, 3), 0);
    assert_eq!(net.pair_overlap(0, 0), 0);
    assert_eq!(net.layer_overlap(0, 1), 2.0 / 3.0);
    assert_eq!(net.layer_overlap(1, 0), 2.0 / 3.0);
    assert_eq!(net.layer_overlap(0, 2), 0.0);
    assert_eq!(net.layer_overlap(0, 0), 1.0);
    // Of the pairs 10-20, 10-30, 20-30 and 20-40, the first two are in two layers.
    assert_eq!(net.edge_overlap(), 0.5);
}

#[test]
fn spearman_with_ties_by_both_methods() {
    let mut net = households();
    // Giving: 8, 2, 0, 0 and 4, 0, 1, 0. Ranks 4, 3, 1.5, 1.5 and 4, 1.5, 3, 1.5.
    assert_eq!(
        multiplex::average_ranks(&[8.0, 2.0, 0.0, 0.0]),
        [4.0, 3.0, 1.5, 1.5]
    );
    assert_eq!(net.layer_correlation(0, 1, Out, Out), Ok(0.5));
    net.set_correlation_method(Method::NoTiesFormula);
    // Differences 0, 1.5, -1.5, 0: 1 - 6 * 4.5 / (4 * 15).
    assert_eq!(net.layer_correlation(0, 1, Out, Out), Ok(1.0 - 27.0 / 60.0));
    // A matrix is the single reporter for every two layers, in layer order.
    for method in [Method::PearsonOnRanks, Method::NoTiesFormula] {
        net.set_correlation_method(method);
        for (p, q) in [(Out, Out), (In, In), (Out, In), (Any, Any)] {
            let matrix = net.correlation_matrix(p, q);
            assert_eq!(matrix.len(), 3);
            for (alpha, row) in matrix.iter().enumerate() {
                assert_eq!(row.len(), 3);
                for (beta, &value) in row.iter().enumerate() {
                    assert_eq!(
                        value.to_bits(),
                        net.layer_correlation(alpha, beta, p, q).unwrap().to_bits(),
                        "{alpha} {beta}"
                    );
                }
            }
            if p == q {
                for (alpha, row) in matrix.iter().enumerate() {
                    assert_eq!(row[alpha], 1.0);
                }
            }
        }
    }
}

#[test]
fn interconnectedness_by_activity_direction() {
    let mut net = households();
    // k = 2, 3, 2, 1: 2 + 6 + 2 + 0 over 4 * 3 * 2.
    assert_eq!(net.interlayer_links(), 10);
    assert_eq!(net.interconnectedness(), 10.0 / 24.0);
    assert_eq!(net.relative_interconnectedness(), Ok(1.0));
    net.set_activity(Out);
    assert_eq!(net.interconnectedness(), 4.0 / 24.0);
    assert_eq!(net.relative_interconnectedness(), Ok(1.0));
    net.set_activity(In);
    assert_eq!(net.interconnectedness(), 6.0 / 24.0);
    assert_eq!(net.relative_interconnectedness(), Ok(1.0));
}

#[test]
fn the_relative_measure_follows_the_models_own_changes() {
    let mut net = households();
    // The model drops the kin link: 20 is in two layers now, 40 in none. 2 + 2 + 2 of 10.
    net.replace_links(vec![
        net.layers()[0].edges.clone(),
        net.layers()[1].edges.clone(),
        vec![],
    ])
    .unwrap();
    assert_eq!(net.relative_interconnectedness(), Ok(0.6));
    assert_eq!(net.interconnectedness(), 6.0 / 24.0);
    assert_eq!(net.components(), [vec![0, 1, 2], vec![3]]);
    assert_eq!(net.largest_component_share(), 0.75);
    assert!(net.replace_links(vec![vec![], vec![]]).is_err());
    assert!(
        net.replace_links(vec![vec![edge(0, 9, 1.0)], vec![], vec![]])
            .is_err()
    );
}

#[test]
fn components() {
    let net = households();
    assert_eq!(net.components(), [vec![0, 1, 2, 3]]);
    assert_eq!(net.largest_component_share(), 1.0);
    // Two pairs and a single node: the pair with the smallest who first, the single last.
    let split = Multiplex::new(
        vec![1, 2, 3, 4, 5],
        vec![
            Layer::new("a", true, vec![edge(3, 1, 1.0)]),
            Layer::new("b", false, vec![edge(2, 0, 1.0)]),
        ],
    )
    .unwrap();
    assert_eq!(split.components(), [vec![0, 2], vec![1, 3], vec![4]]);
    assert_eq!(split.largest_component_share(), 0.4);
}

#[test]
fn a_link_from_a_node_to_itself() {
    // An edge list can have one; NetLogo can't. It counts in and out, once among all, and
    // makes no pair and no neighbor.
    let net = Multiplex::new(
        vec![1, 2],
        vec![
            Layer::new("own", true, vec![edge(0, 0, 7.0)]),
            Layer::new("gift", true, vec![edge(0, 1, 2.0)]),
        ],
    )
    .unwrap();
    for direction in Direction::ALL {
        assert_eq!(net.degrees(0, direction), [1, 0]);
        assert_eq!(net.layer_strengths(0, direction), [7.0, 0.0]);
    }
    assert_eq!(net.layer_count(0, In), 1);
    assert_eq!(net.layer_count(0, Out), 2);
    assert_eq!(net.aggregate_degree(0, Any), 1);
    assert_eq!(net.pair_overlap(0, 1), 1);
    assert_eq!(net.layer_overlap(0, 1), 0.0);
    assert_eq!(net.edge_overlap(), 0.0);
}

#[test]
fn the_words_the_primitives_take() {
    assert_eq!(Direction::parse("in"), Ok(In));
    assert_eq!(Direction::parse("out"), Ok(Out));
    assert_eq!(Direction::parse("any"), Ok(Any));
    assert_eq!(Direction::parse("total"), Ok(Any));
    assert!(Direction::parse("both").is_err());
    assert_eq!(
        Method::parse("pearson-on-ranks"),
        Ok(Method::PearsonOnRanks)
    );
    assert_eq!(Method::parse("no-ties-formula"), Ok(Method::NoTiesFormula));
    assert!(Method::parse("kendall").is_err());
    for direction in Direction::ALL {
        assert_eq!(Direction::parse(direction.word()), Ok(direction));
    }
}
