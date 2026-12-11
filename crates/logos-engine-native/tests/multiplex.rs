//! The `multiplex` extension on the native engine: every
//! primitive of `multiplex/primitives.toml`, run from NetLogo code, against the function of
//! `crates/multiplex` that the specification names for it, bit for bit.
//!
//! - The seeded network of `corpus/multiplex/` is read by `multiplex:import-edgelist`; the
//!   same file read by the crate is the reference each measure is held to.
//! - The curves of `corpus/multiplex/recorded.txt`, random draws included, come out of
//!   `multiplex:robustness-curve` to the bit.
//! - Removals take their links from the model, and a restore puts them back.
//! - The replication of Baggio et al. (2016) runs from NetLogo code
//!   (`corpus/multiplex/alaska/replication.nls`) and gives the crate's numbers. The networks
//!   are GPL data outside the repository: that test reads the folder `LOGOS_ALASKA_DATA` names
//!   and passes without it, saying it was skipped.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use logos_engine_native::prims::MultiplexOp;
use logos_engine_native::{Interface, Model, Topology, Value};
use multiplex::edgelist::{EdgeList, LayerKey};
use multiplex::{
    Cascade, Criterion, Direction, Edge, Experiment, MersenneTwister, Method, Multiplex, Targeting,
    Unit, alaska, corpus,
};
use logos_syntax::Language;

// ---- What a reporter gave, in a form that compares numbers by their bits ----------------------

#[derive(Debug, Clone, PartialEq)]
enum Tree {
    Number(u64),
    Text(String),
    Truth(bool),
    Turtle(u32),
    List(Vec<Tree>),
    Other(String),
}

fn tree(value: &Value) -> Tree {
    match value {
        Value::Number(n) => Tree::Number(n.to_bits()),
        Value::String(s) => Tree::Text(s.to_string()),
        Value::Boolean(b) => Tree::Truth(*b),
        Value::Turtle(who) => Tree::Turtle(who.0),
        Value::List(items) => Tree::List(items.iter().map(tree).collect()),
        other => Tree::Other(format!("{other:?}")),
    }
}

fn number(n: f64) -> Tree {
    Tree::Number(n.to_bits())
}

fn count(n: usize) -> Tree {
    number(n as f64)
}

fn text(s: &str) -> Tree {
    Tree::Text(s.to_string())
}

fn list(items: impl IntoIterator<Item = Tree>) -> Tree {
    Tree::List(items.into_iter().collect())
}

fn texts<S: AsRef<str>>(items: impl IntoIterator<Item = S>) -> Tree {
    list(items.into_iter().map(|s| text(s.as_ref())))
}

fn numbers(items: impl IntoIterator<Item = f64>) -> Tree {
    list(items.into_iter().map(number))
}

/// The numbers of a list a reporter gave.
fn plain(tree: &Tree) -> Vec<f64> {
    match tree {
        Tree::List(items) => items
            .iter()
            .map(|item| match item {
                Tree::Number(bits) => f64::from_bits(*bits),
                other => panic!("not a number: {other:?}"),
            })
            .collect(),
        other => panic!("not a list: {other:?}"),
    }
}

// ---- Models ----------------------------------------------------------------------------------

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The language with the extensions' primitives, `multiplex`'s among them.
fn language() -> Arc<Language> {
    static LANGUAGE: OnceLock<Arc<Language>> = OnceLock::new();
    LANGUAGE
        .get_or_init(|| {
            Arc::new(
                Language::from_table(&logos_syntax::builtin::with_extensions(common::table()))
                    .unwrap(),
            )
        })
        .clone()
}

fn model(sources: &[&str], directory: &Path) -> Model {
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    let mut model = Model::new(language(), sources, &interface, topology, 0)
        .unwrap_or_else(|e| panic!("the code doesn't compile: {e}"));
    model.set_directory(directory);
    model
}

fn run(model: &mut Model, commands: &str) {
    model
        .run(commands)
        .unwrap_or_else(|e| panic!("{commands}: {e}"));
}

fn report(model: &mut Model, reporter: &str) -> Tree {
    tree(
        &model
            .report(reporter)
            .unwrap_or_else(|e| panic!("{reporter}: {e}")),
    )
}

/// Runs a removal, a command, and reads what it took with `multiplex:last-removed`.
fn removing(model: &mut Model, command: &str) -> Tree {
    run(model, command);
    report(model, "multiplex:last-removed")
}

/// The message of the error a reporter gives.
fn refused(model: &mut Model, reporter: &str) -> String {
    match model.report(reporter) {
        Ok(value) => panic!("{reporter} reported {value:?}"),
        Err(e) => e.to_string(),
    }
}

/// The message of the error commands give.
fn stopped(model: &mut Model, commands: &str) -> String {
    match model.run(commands) {
        Ok(_) => panic!("{commands} ran"),
        Err(e) => e.to_string(),
    }
}

/// A string as NetLogo code writes it.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The declarations of a model whose layers are a key's: the extension and one link breed per
/// layer, named as the layer.
fn declarations(key: &LayerKey) -> String {
    let mut code = String::from("extensions [ multiplex ]\n");
    for layer in &key.layers {
        let kind = if layer.directed {
            "directed-link-breed"
        } else {
            "undirected-link-breed"
        };
        code.push_str(&format!("{kind} [ {0} {0}-link ]\n", layer.name));
    }
    code
}

/// `[[1 "name"] ...]`: the key's layers for `multiplex:import-edgelist`.
fn layer_map(key: &LayerKey) -> String {
    let entries: Vec<String> = key
        .layers
        .iter()
        .map(|l| format!("[{} {}]", l.number, quoted(&l.name)))
        .collect();
    format!("[{}]", entries.join(" "))
}

/// `["name" ...]`: the key's layer names.
fn layer_names(key: &LayerKey) -> String {
    let names: Vec<String> = key.layers.iter().map(|l| quoted(&l.name)).collect();
    format!("[{}]", names.join(" "))
}

/// `[["attribute" "value"] ...]`: one layer's attributes.
fn attribute_pairs(attributes: &[(String, String)]) -> String {
    let pairs: Vec<String> = attributes
        .iter()
        .map(|(name, value)| format!("[{} {}]", quoted(name), quoted(value)))
        .collect();
    format!("[{}]", pairs.join(" "))
}

/// The network as the engine holds it: each layer's links in link order (by the ends' who
/// numbers), where the file has them in the order they were drawn.
fn in_link_order(net: &Multiplex) -> Multiplex {
    let mut net = net.clone();
    let sorted: Vec<Vec<Edge>> = net
        .layers()
        .iter()
        .map(|layer| {
            let mut edges = layer.edges.clone();
            edges.sort_by_key(|e| (e.from, e.to));
            edges
        })
        .collect();
    net.replace_links(sorted).unwrap();
    net
}

/// The seeded network in a model, read from the corpus by the extension, and the same read by
/// the crate.
fn seeded() -> (Model, Multiplex) {
    let folder = repository().join("corpus/multiplex");
    let key =
        LayerKey::parse(&std::fs::read_to_string(folder.join("seeded.layers")).unwrap()).unwrap();
    let edges =
        EdgeList::parse(&std::fs::read_to_string(folder.join("seeded.edges")).unwrap()).unwrap();
    let net = in_link_order(&edges.multiplex_over((0..30).collect(), &key).unwrap());
    let code = format!("{}links-own [ weight cost ]\n", declarations(&key));
    let mut m = model(&[&code], &folder);
    run(
        &mut m,
        &format!(
            "multiplex:import-edgelist \"seeded.edges\" {} multiplex:set-context turtles {}",
            layer_map(&key),
            layer_names(&key)
        ),
    );
    for layer in &key.layers {
        run(
            &mut m,
            &format!(
                "multiplex:set-layer-attributes {} {}",
                quoted(&layer.name),
                attribute_pairs(&layer.attributes)
            ),
        );
    }
    (m, net)
}

const DIRECTIONS: [&str; 3] = ["in", "out", "any"];

fn direction(word: &str) -> Direction {
    Direction::parse(word).unwrap()
}

/// A scratch folder of this test's own.
fn scratch(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("multiplex-{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

// ---- The specification ------------------------------------------------------------------------

#[test]
fn the_engine_runs_what_the_specification_lists() {
    let text = std::fs::read_to_string(repository().join("multiplex/primitives.toml")).unwrap();
    let file: toml::Value = toml::from_str(&text).unwrap();
    let mut listed = BTreeSet::new();
    for primitive in file["primitive"].as_array().unwrap() {
        let name = primitive["name"].as_str().unwrap();
        assert_eq!(primitive["engine"].as_str(), Some("done"), "{name}");
        listed.insert(name.to_string());
        // A node reporter's observer form.
        if let Some(of) = primitive.get("of") {
            listed.insert(of.as_str().unwrap().to_string());
        }
    }
    let engine: BTreeSet<String> = MultiplexOp::names()
        .into_iter()
        .map(str::to_string)
        .collect();
    assert_eq!(
        listed, engine,
        "multiplex/primitives.toml and the engine's primitives"
    );
    assert_eq!(engine.len(), 47);
    // The parser knows each one, as a command or a reporter as the specification has it.
    let table: Vec<_> = logos_syntax::builtin::extension_primitives()
        .into_iter()
        .filter(|p| p.extension.as_deref() == Some("multiplex"))
        .collect();
    let known: BTreeSet<String> = table.iter().map(|p| p.name.to_ascii_lowercase()).collect();
    assert_eq!(known, engine, "extensions.txt and the engine's primitives");
    for primitive in file["primitive"].as_array().unwrap() {
        let name = primitive["name"].as_str().unwrap();
        let row = table
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .unwrap();
        assert_eq!(
            row.returns.is_some(),
            primitive["kind"].as_str() == Some("reporter"),
            "{name}"
        );
        assert_eq!(
            row.args.len(),
            primitive["inputs"].as_array().unwrap().len(),
            "{name}"
        );
    }
}

// ---- The measures -----------------------------------------------------------------------------

#[test]
fn the_context_is_the_crates() {
    let (mut m, net) = seeded();
    assert_eq!(report(&mut m, "multiplex:layers"), texts(net.layer_names()));
    for (attribute, value) in [("relation", "s2"), ("resource", "r3"), ("role", "produce")] {
        let layers = net.layers_where(attribute, value).unwrap();
        assert_eq!(
            report(
                &mut m,
                &format!("multiplex:layers-where \"{attribute}\" \"{value}\"")
            ),
            texts(layers.iter().map(|&l| net.layers()[l].name.clone()))
        );
    }
    assert_eq!(
        report(&mut m, "multiplex:layers-where \"relation\" \"none\""),
        list([])
    );
    for attribute in ["relation", "resource", "role"] {
        assert_eq!(
            report(&mut m, &format!("multiplex:groups \"{attribute}\"")),
            texts(net.groups(attribute).unwrap())
        );
    }
    let pair = |name: &str, value: Tree| list([text(name), value]);
    assert_eq!(
        report(&mut m, "multiplex:info"),
        list([
            pair("nodes", count(30)),
            pair("layers", count(12)),
            pair("activity", text("any")),
            pair("correlation-method", text("pearson-on-ranks")),
            pair("cascade", text("activity")),
            pair("weight", text("weight")),
            pair("implementation", text("native")),
        ])
    );
    assert_eq!(
        report(&mut m, "multiplex:import-report"),
        list([
            pair("rows", count(480)),
            pair("links", count(480)),
            pair("turtles", count(30)),
            pair("interlayer-rows", count(0)),
            pair("interlayer-weight", number(0.0)),
            pair("self-links", count(0)),
            pair("repeated-rows", count(0)),
        ])
    );
    // The settings are the context's words, and a new context starts with each as it is unless
    // set; the weight variable stays.
    run(
        &mut m,
        "multiplex:set-activity \"out\" multiplex:set-correlation-method \"no-ties-formula\" \
         multiplex:set-cascade \"flow\" multiplex:set-weight \"cost\"",
    );
    assert_eq!(
        report(&mut m, "map [ entry -> item 1 entry ] multiplex:info"),
        list([
            count(30),
            count(12),
            text("out"),
            text("no-ties-formula"),
            text("flow"),
            text("cost"),
            text("native"),
        ])
    );
    run(
        &mut m,
        "multiplex:set-context (turtles with [ who < 10 ]) [\"r1-s1\" \"R2-S2\"]",
    );
    assert_eq!(
        report(&mut m, "multiplex:info"),
        list([
            pair("nodes", count(10)),
            pair("layers", count(2)),
            pair("activity", text("any")),
            pair("correlation-method", text("pearson-on-ranks")),
            pair("cascade", text("activity")),
            pair("weight", text("cost")),
            pair("implementation", text("native")),
        ])
    );
    // A layer keeps its name as the model wrote it, and is found whatever the case.
    assert_eq!(
        report(&mut m, "multiplex:layers"),
        texts(["r1-s1", "R2-S2"])
    );
    assert_eq!(
        report(&mut m, "multiplex:layer-overlap \"R1-S1\" \"r2-s2\""),
        report(&mut m, "multiplex:layer-overlap \"r1-s1\" \"R2-S2\"")
    );
}

#[test]
fn the_node_measures_are_the_crates() {
    let (mut m, net) = seeded();
    let nodes = 0..net.nodes();
    // Each measure for every node, as the turtle's own reporter and as the observer's.
    let mut both = |own: String, of: String, expected: Tree| {
        assert_eq!(
            report(&mut m, &format!("map [ t -> [ {own} ] of t ] sort turtles")),
            expected,
            "{own}"
        );
        assert_eq!(
            report(&mut m, &format!("map [ t -> {of} ] sort turtles")),
            expected,
            "{of}"
        );
    };
    for word in DIRECTIONS {
        let d = direction(word);
        both(
            format!("multiplex:layer-count \"{word}\""),
            format!("multiplex:layer-count-of t \"{word}\""),
            list(nodes.clone().map(|i| count(net.layer_count(i, d)))),
        );
        both(
            format!("multiplex:degree \"{word}\""),
            format!("multiplex:degree-of t \"{word}\""),
            numbers(nodes.clone().map(|i| net.degree(i, d) as f64)),
        );
        both(
            format!("multiplex:aggregate-degree \"{word}\""),
            format!("multiplex:aggregate-degree-of t \"{word}\""),
            list(nodes.clone().map(|i| count(net.aggregate_degree(i, d)))),
        );
        both(
            format!("multiplex:strengths \"{word}\""),
            format!("multiplex:strengths-of t \"{word}\""),
            list(nodes.clone().map(|i| numbers(net.strengths(i, d)))),
        );
        both(
            format!("multiplex:participation \"{word}\""),
            format!("multiplex:participation-of t \"{word}\""),
            numbers(nodes.clone().map(|i| net.participation(i, d))),
        );
        both(
            format!("multiplex:weighted-participation \"{word}\""),
            format!("multiplex:weighted-participation-of t \"{word}\""),
            numbers(nodes.clone().map(|i| net.weighted_participation(i, d))),
        );
        for (l, layer) in net.layers().iter().enumerate() {
            both(
                format!("multiplex:strength \"{}\" \"{word}\"", layer.name),
                format!("multiplex:strength-of t \"{}\" \"{word}\"", layer.name),
                numbers(nodes.clone().map(|i| net.strength(i, l, d))),
            );
        }
    }
    both(
        "multiplex:removed?".to_string(),
        "multiplex:removed?-of t".to_string(),
        list(nodes.clone().map(|_| Tree::Truth(false))),
    );
}

#[test]
fn the_pair_and_network_measures_are_the_crates() {
    let (mut m, net) = seeded();
    let (n, layers) = (net.nodes(), net.layers().len());
    assert_eq!(
        report(
            &mut m,
            "map [ a -> map [ b -> multiplex:pair-overlap a b ] sort turtles ] sort turtles"
        ),
        list((0..n).map(|a| list((0..n).map(|b| count(net.pair_overlap(a, b))))))
    );
    assert_eq!(
        report(
            &mut m,
            "map [ a -> map [ b -> multiplex:layer-overlap a b ] multiplex:layers ] \
             multiplex:layers"
        ),
        list((0..layers).map(|a| numbers((0..layers).map(|b| net.layer_overlap(a, b)))))
    );
    assert_eq!(
        report(&mut m, "multiplex:edge-overlap"),
        number(net.edge_overlap())
    );
    // The correlations, by both tie methods, in every pair of directions.
    for method in [Method::PearsonOnRanks, Method::NoTiesFormula] {
        let mut net = net.clone();
        net.set_correlation_method(method);
        run(
            &mut m,
            &format!("multiplex:set-correlation-method \"{}\"", method.word()),
        );
        for p in ["in", "out", "total"] {
            for q in ["in", "out", "total"] {
                assert_eq!(
                    report(
                        &mut m,
                        &format!("multiplex:correlation-matrix \"{p}\" \"{q}\"")
                    ),
                    list(
                        net.correlation_matrix(direction(p), direction(q))
                            .into_iter()
                            .map(numbers)
                    ),
                    "{p} {q}"
                );
            }
        }
        assert_eq!(
            report(
                &mut m,
                "map [ a -> map [ b -> multiplex:layer-correlation a b \"out\" \"in\" ] \
                 multiplex:layers ] multiplex:layers"
            ),
            list((0..layers).map(|a| {
                numbers((0..layers).map(|b| {
                    net.layer_correlation(a, b, Direction::Out, Direction::In)
                        .unwrap()
                }))
            }))
        );
    }
    for word in DIRECTIONS {
        let mut net = net.clone();
        net.set_activity(direction(word));
        run(&mut m, &format!("multiplex:set-activity \"{word}\""));
        assert_eq!(
            report(&mut m, "multiplex:interconnectedness"),
            number(net.interconnectedness()),
            "{word}"
        );
        assert_eq!(
            report(&mut m, "multiplex:relative-interconnectedness"),
            number(1.0),
            "{word}"
        );
    }
    assert_eq!(
        report(&mut m, "multiplex:components"),
        list(
            net.components()
                .iter()
                .map(|c| list(c.iter().map(|&i| Tree::Turtle(i as u32))))
        )
    );
    assert_eq!(
        report(&mut m, "multiplex:largest-component-share"),
        number(net.largest_component_share())
    );
}

#[test]
fn the_rankings_are_the_crates() {
    let (mut m, net) = seeded();
    let node_criteria = [
        Criterion::OutStrength,
        Criterion::InStrength,
        Criterion::TotalStrength,
        Criterion::LayerCount,
        Criterion::Degree,
        Criterion::Participation,
        Criterion::InterconnectednessLoss,
    ];
    for criterion in node_criteria {
        assert_eq!(
            report(
                &mut m,
                &format!("multiplex:rank-nodes \"{}\"", criterion.word())
            ),
            list(
                net.rank_nodes(criterion)
                    .unwrap()
                    .iter()
                    .map(|&i| Tree::Turtle(i as u32))
            ),
            "{}",
            criterion.word()
        );
    }
    let group_criteria = [
        Criterion::OutStrength,
        Criterion::InStrength,
        Criterion::TotalStrength,
        Criterion::LayerCount,
        Criterion::Degree,
        Criterion::NodeCount,
        Criterion::InterconnectednessLoss,
    ];
    for attribute in ["relation", "resource"] {
        for criterion in group_criteria {
            assert_eq!(
                report(
                    &mut m,
                    &format!(
                        "multiplex:rank-groups \"{attribute}\" \"{}\"",
                        criterion.word()
                    )
                ),
                texts(net.rank_groups(attribute, criterion).unwrap()),
                "{attribute} {}",
                criterion.word()
            );
        }
    }
    // What the crate refuses, the engine refuses in the crate's words.
    let refusal = net.rank_nodes(Criterion::NodeCount).unwrap_err();
    assert_eq!(
        refused(&mut m, "multiplex:rank-nodes \"node-count\""),
        format!("Extension exception: {refusal}")
    );
    // The model's own order: the nodes not removed, each once.
    assert_eq!(
        report(
            &mut m,
            "multiplex:rank-nodes (list turtle 7 turtle 2 turtle 7 turtle 29)"
        ),
        list([Tree::Turtle(7), Tree::Turtle(2), Tree::Turtle(29)])
    );
    assert_eq!(
        report(
            &mut m,
            "multiplex:rank-groups \"relation\" [\"s3\" \"s1\" \"s3\"]"
        ),
        texts(["s3", "s1"])
    );
    assert_eq!(
        removing(&mut m, "multiplex:remove-nodes (turtle-set turtle 7)"),
        count(net.clone().remove_nodes(&[7]))
    );
    assert_eq!(
        removing(&mut m, "multiplex:remove-group \"relation\" \"s3\""),
        count({
            let mut net = net.clone();
            net.remove_nodes(&[7]);
            net.remove_group("relation", "s3").unwrap()
        })
    );
    assert_eq!(
        report(
            &mut m,
            "multiplex:rank-nodes (list turtle 7 turtle 2 turtle 7 turtle 29)"
        ),
        list([Tree::Turtle(2), Tree::Turtle(29)])
    );
    assert_eq!(
        report(
            &mut m,
            "multiplex:rank-groups \"relation\" [\"s3\" \"s1\" \"s3\"]"
        ),
        texts(["s1"])
    );
}

// ---- Removals, snapshots and the model's own changes ------------------------------------------

/// The model's network is the crate's: the same links with the same weights in the same order
/// (the two written out as edge lists), the same marks and the same measures.
fn same_state(m: &mut Model, net: &Multiplex, folder: &Path, what: &str) {
    let file = folder.join("state.edges");
    run(m, "multiplex:export-edgelist \"state.edges\"");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        EdgeList::of(net).write(),
        "{what}: the links"
    );
    assert_eq!(
        m.world().link_count(),
        net.layers().iter().map(|l| l.edges.len()).sum::<usize>(),
        "{what}: the number of links"
    );
    assert_eq!(
        report(m, "map [ t -> multiplex:removed?-of t ] sort turtles"),
        list((0..net.nodes()).map(|i| Tree::Truth(net.is_removed(i)))),
        "{what}: the marks"
    );
    assert_eq!(
        report(m, "multiplex:interconnectedness"),
        number(net.interconnectedness()),
        "{what}"
    );
    assert_eq!(
        report(m, "multiplex:relative-interconnectedness"),
        number(net.relative_interconnectedness().unwrap()),
        "{what}"
    );
    assert_eq!(
        report(m, "multiplex:components"),
        list(
            net.components()
                .iter()
                .map(|c| list(c.iter().map(|&i| Tree::Turtle(i as u32))))
        ),
        "{what}"
    );
    assert_eq!(
        report(m, "multiplex:largest-component-share"),
        number(net.largest_component_share()),
        "{what}"
    );
    assert_eq!(
        report(
            m,
            "map [ t -> multiplex:strengths-of t \"any\" ] sort turtles"
        ),
        list((0..net.nodes()).map(|i| numbers(net.strengths(i, Direction::Any)))),
        "{what}"
    );
}

#[test]
fn removals_take_the_models_links_and_a_restore_puts_them_back() {
    let (mut m, base) = seeded();
    let folder = scratch("removals");
    m.set_directory(&folder);
    // The links carry more than a weight: a restore gives each back as it was.
    run(
        &mut m,
        "ask links [ set cost [who] of end1 * 100 + [who] of end2 set color red \
         set thickness 0.5 set label \"kept\" ] multiplex:snapshot \"start\"",
    );
    let everything = "map [ l -> (list [who] of [end1] of l [who] of [end2] of l (word [breed] \
                      of l) [weight] of l [cost] of l [color] of l [thickness] of l [label] of \
                      l [hidden?] of l) ] sort links";
    let before = report(&mut m, everything);
    for cascade in [Cascade::None, Cascade::Activity, Cascade::Flow] {
        let what = cascade.word();
        let mut net = base.clone();
        net.set_cascade(cascade);
        net.snapshot("start");
        run(&mut m, &format!("multiplex:set-cascade \"{what}\""));
        same_state(&mut m, &net, &folder, what);

        assert_eq!(
            removing(
                &mut m,
                "multiplex:remove-nodes (turtle-set turtle 3 turtle 11 turtle 20)"
            ),
            count(net.remove_nodes(&[3, 11, 20])),
            "{what}"
        );
        same_state(&mut m, &net, &folder, what);
        // No turtle died.
        assert_eq!(report(&mut m, "count turtles"), count(30));

        let layers = [net.layer("r2-s1").unwrap(), net.layer("r3-s4").unwrap()];
        assert_eq!(
            removing(&mut m, "multiplex:remove-layers [\"r2-s1\" \"r3-s4\"]"),
            count(net.remove_layers(&layers)),
            "{what}"
        );
        same_state(&mut m, &net, &folder, what);

        assert_eq!(
            removing(&mut m, "multiplex:remove-group \"relation\" \"s3\""),
            count(net.remove_group("relation", "s3").unwrap()),
            "{what}"
        );
        same_state(&mut m, &net, &folder, what);
        // Removed again, a node gives up nothing more.
        assert_eq!(
            removing(&mut m, "multiplex:remove-nodes (turtle-set turtle 3)"),
            count(net.remove_nodes(&[3])),
            "{what}"
        );

        // A second snapshot, taken with parts removed, is its own reference.
        net.snapshot("after");
        run(&mut m, "multiplex:snapshot \"after\"");
        assert_eq!(
            report(&mut m, "multiplex:relative-interconnectedness"),
            number(1.0),
            "{what}"
        );

        net.restore("start").unwrap();
        run(&mut m, "multiplex:restore \"start\"");
        same_state(&mut m, &net, &folder, what);
        assert_eq!(report(&mut m, everything), before, "{what}");

        net.restore("after").unwrap();
        run(&mut m, "multiplex:restore \"after\"");
        same_state(&mut m, &net, &folder, what);
        net.restore("start").unwrap();
        run(&mut m, "multiplex:restore \"start\"");
        assert_eq!(report(&mut m, everything), before, "{what}");
    }
    assert_eq!(
        stopped(&mut m, "multiplex:restore \"never\""),
        "Extension exception: there is no snapshot \"never\""
    );
}

#[test]
fn the_measures_follow_the_models_links_and_weights() {
    let (mut m, base) = seeded();
    let folder = scratch("follow");
    m.set_directory(&folder);
    let mut net = base.clone();
    net.snapshot("start");
    same_state(&mut m, &net, &folder, "as read");

    // The model kills links itself: the next measure sees it.
    run(&mut m, "ask turtle 3 [ ask my-out-links [ die ] ]");
    let without: Vec<Vec<Edge>> = net
        .layers()
        .iter()
        .map(|l| l.edges.iter().copied().filter(|e| e.from != 3).collect())
        .collect();
    net.replace_links(without).unwrap();
    same_state(&mut m, &net, &folder, "links killed");
    assert!(net.relative_interconnectedness().unwrap() < 1.0);

    // And changes weights.
    run(&mut m, "ask links [ set weight weight * 1.5 ]");
    let heavier: Vec<Vec<Edge>> = net
        .layers()
        .iter()
        .map(|l| {
            l.edges
                .iter()
                .map(|e| Edge {
                    weight: e.weight * 1.5,
                    ..*e
                })
                .collect()
        })
        .collect();
    net.replace_links(heavier).unwrap();
    same_state(&mut m, &net, &folder, "weights changed");

    // Another weight variable; and with a variable no breed has, every weight is 1.
    run(
        &mut m,
        "ask links [ set cost 2 ] multiplex:set-weight \"cost\"",
    );
    assert_eq!(
        report(&mut m, "[ multiplex:strengths \"out\" ] of turtle 5"),
        numbers((0..net.layers().len()).map(|l| 2.0 * net.degrees(l, Direction::Out)[5] as f64))
    );
    run(&mut m, "multiplex:set-weight \"nothing\"");
    assert_eq!(
        report(&mut m, "[ multiplex:strengths \"in\" ] of turtle 5"),
        numbers((0..net.layers().len()).map(|l| net.degrees(l, Direction::In)[5] as f64))
    );
    run(
        &mut m,
        "multiplex:set-weight \"label\" ask links [ set label \"heavy\" ]",
    );
    assert!(
        refused(&mut m, "multiplex:edge-overlap").contains("which is not a number"),
        "a weight that is no number"
    );
    run(&mut m, "multiplex:set-weight \"weight\"");

    // A turtle made after the context was set is not a node, and its links are not in the
    // network.
    run(
        &mut m,
        "crt 1 [ create-r1-s1-link-to turtle 0 [ set weight 5 ] ]",
    );
    run(&mut m, "multiplex:export-edgelist \"state.edges\"");
    assert_eq!(
        std::fs::read_to_string(folder.join("state.edges")).unwrap(),
        EdgeList::of(&net).write()
    );
    assert_eq!(
        report(&mut m, "multiplex:interconnectedness"),
        number(net.interconnectedness())
    );
    assert_eq!(
        refused(&mut m, "[ multiplex:layer-count \"any\" ] of turtle 30"),
        "Extension exception: turtle 30 is not a node of the context"
    );
    assert_eq!(
        refused(&mut m, "multiplex:pair-overlap turtle 0 turtle 30"),
        "Extension exception: turtle 30 is not a node of the context"
    );
    // A node that dies stays a node, without links.
    run(&mut m, "ask turtle 30 [ die ] ask turtle 9 [ die ]");
    let without: Vec<Vec<Edge>> = net
        .layers()
        .iter()
        .map(|l| {
            l.edges
                .iter()
                .copied()
                .filter(|e| e.from != 9 && e.to != 9)
                .collect()
        })
        .collect();
    net.replace_links(without).unwrap();
    assert_eq!(
        report(&mut m, "multiplex:interconnectedness"),
        number(net.interconnectedness())
    );
    assert_eq!(
        report(&mut m, "item 0 multiplex:info"),
        list([text("nodes"), count(30)])
    );
}

#[test]
fn the_removals_are_commands_and_the_count_is_a_reporter_that_changes_nothing() {
    let (mut m, net) = seeded();
    // Before any removal nothing was removed, and a new context starts again.
    assert_eq!(report(&mut m, "multiplex:last-removed"), count(0));
    let took = removing(
        &mut m,
        "multiplex:remove-nodes (turtle-set turtle 3 turtle 11)",
    );
    let expected = count(net.clone().remove_nodes(&[3, 11]));
    assert_eq!(took, expected);
    assert_ne!(took, count(0));
    // Asking for the count again and again, as a monitor or a plot pen does, takes nothing and
    // changes nothing: the links, the count and the measures stay as they were.
    let links = m.world().link_count();
    let interconnectedness = report(&mut m, "multiplex:interconnectedness");
    assert_eq!(
        report(
            &mut m,
            "map [ i -> multiplex:last-removed ] n-values 200 [ i -> i ]"
        ),
        list((0..200).map(|_| expected.clone()))
    );
    assert_eq!(
        report(&mut m, "[ multiplex:last-removed ] of turtles"),
        list((0..30).map(|_| expected.clone()))
    );
    assert_eq!(m.world().link_count(), links);
    assert_eq!(
        report(&mut m, "multiplex:interconnectedness"),
        interconnectedness
    );
    // Each removal replaces the count, and a restore and a new context reset it.
    run(&mut m, "multiplex:snapshot \"s\"");
    assert_eq!(
        removing(&mut m, "multiplex:remove-layers [\"r1-s1\"]"),
        count({
            let mut net = net.clone();
            net.remove_nodes(&[3, 11]);
            net.remove_layers(&[0])
        })
    );
    run(&mut m, "multiplex:restore \"s\"");
    assert_eq!(report(&mut m, "multiplex:last-removed"), count(0));
    run(&mut m, "multiplex:remove-group \"relation\" \"s2\"");
    assert_ne!(report(&mut m, "multiplex:last-removed"), count(0));
    run(&mut m, "multiplex:set-context turtles [\"r1-s1\"]");
    assert_eq!(report(&mut m, "multiplex:last-removed"), count(0));
    // A removal is a command: as a reporter it doesn't compile, and no removal is run in a
    // reporter, so nothing can remove by being asked.
    for text in [
        "multiplex:remove-nodes (turtle-set turtle 3)",
        "multiplex:remove-layers [\"r1-s1\"]",
        "multiplex:remove-group \"relation\" \"s2\"",
    ] {
        assert!(m.report(text).is_err(), "{text}");
    }
    assert!(
        m.run("let gone multiplex:remove-nodes (turtle-set turtle 3)")
            .is_err()
    );
}

// ---- The recorded curves ----------------------------------------------------------------------

/// One case of `recorded.txt`: its name, and each step's three numbers as bits.
fn recorded() -> Vec<(String, Vec<[u64; 3]>)> {
    let text = std::fs::read_to_string(repository().join("corpus/multiplex/recorded.txt")).unwrap();
    let mut cases: Vec<(String, Vec<[u64; 3]>)> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            [] => {}
            [first, ..] if first.starts_with('#') => {}
            ["case", name, ..] => cases.push((name.to_string(), Vec::new())),
            [fraction, mean, sd, ..] => {
                let bits = |word: &str| u64::from_str_radix(word, 16).unwrap();
                cases
                    .last_mut()
                    .unwrap()
                    .1
                    .push([bits(fraction), bits(mean), bits(sd)]);
            }
            _ => panic!("recorded.txt: {line}"),
        }
    }
    cases
}

#[test]
fn the_recorded_curves_come_out_to_the_bit() {
    let (mut m, _) = seeded();
    let recorded = recorded();
    let cases = corpus::cases();
    assert_eq!(recorded.len(), cases.len());
    for (case, (name, points)) in cases.iter().zip(&recorded) {
        assert_eq!(case.name, name);
        let unit = match &case.unit {
            Unit::Nodes => "\"nodes\"".to_string(),
            // The one case over some of the nodes takes every second one.
            Unit::Among(nodes) => {
                assert!(nodes.iter().all(|node| node % 2 == 0) && nodes.len() == 15);
                "(turtles with [ who mod 2 = 0 ])".to_string()
            }
            Unit::Groups(attribute) => quoted(attribute),
        };
        let targeting = match &case.targeting {
            Targeting::Random => "\"random\"".to_string(),
            Targeting::Ranked(criterion) => quoted(criterion.word()),
            Targeting::Adaptive(criterion) => format!("[\"adaptive\" \"{}\"]", criterion.word()),
            other => panic!("{other:?}"),
        };
        run(
            &mut m,
            &format!(
                "multiplex:set-cascade \"{}\" multiplex:set-activity \"{}\" random-seed {}",
                case.cascade.word(),
                case.activity.word(),
                case.seed
            ),
        );
        let curve = report(
            &mut m,
            &format!(
                "multiplex:robustness-curve {unit} {targeting} (n-values {} [ i -> i / {} ]) {}",
                case.parts + 1,
                case.parts,
                case.runs
            ),
        );
        assert_eq!(
            curve,
            list(points.iter().map(|p| list(p.map(Tree::Number)))),
            "{name}"
        );
    }
    // A curve runs on a copy: the model has every link it had.
    assert_eq!(m.world().link_count(), 480);
    // The model's own orders: the first two nodes of a list, and the groups of a list.
    let mut m = seeded().0;
    let net = seeded().1;
    let mut rng = MersenneTwister::new(0);
    let ours = net
        .robustness_curve(
            &Unit::Nodes,
            &Targeting::Nodes(vec![17, 4, 22]),
            &[0.0, 1.0 / 30.0, 0.1],
            1,
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        report(
            &mut m,
            "multiplex:robustness-curve \"nodes\" (list turtle 17 turtle 4 turtle 22) (list 0 \
             (1 / 30) 0.1) 1"
        ),
        list(ours.iter().map(|p| numbers([p.fraction, p.mean, p.sd])))
    );
    let ours = net
        .robustness_curve(
            &Unit::Groups("resource".to_string()),
            &Targeting::Groups(vec!["r3".to_string(), "r1".to_string()]),
            &[1.0 / 3.0, 2.0 / 3.0],
            1,
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        report(
            &mut m,
            "multiplex:robustness-curve \"resource\" [\"r3\" \"r1\"] (list (1 / 3) (2 / 3)) 1"
        ),
        list(ours.iter().map(|p| numbers([p.fraction, p.mean, p.sd])))
    );
}

// ---- Reading and writing edge lists -----------------------------------------------------------

const SMALL: &str = "extensions [ multiplex ]
directed-link-breed [ gifts gift ]
undirected-link-breed [ helps help ]
links-own [ weight ]
";

#[test]
fn an_import_reports_what_it_did_not_make() {
    let folder = scratch("import");
    std::fs::write(
        folder.join("small.edges"),
        "nodeFrom layerFrom nodeTo layerTo weight\n\
         # a comment\n\
         1 1 2 1 2.5\n\
         1 1 2 1 0.5\n\
         2 1 1 1 4\n\
         3 2 4 2 1\n\
         4 2 3 2 2\n\
         5 1 5 1 9\n\
         1 1 1 2 7\n\
         2 1 2 2 7\n\
         6 2 1 2\n",
    )
    .unwrap();
    let mut m = model(&[SMALL], &folder);
    // Two turtles are there already; the file's nodes go up to 6.
    run(
        &mut m,
        "crt 2 multiplex:import-edgelist \"small.edges\" [[1 \"gifts\"] [2 \"helps\"]]",
    );
    let pair = |name: &str, value: Tree| list([text(name), value]);
    assert_eq!(
        report(&mut m, "multiplex:import-report"),
        list([
            pair("rows", count(9)),
            pair("links", count(4)),
            pair("turtles", count(5)),
            pair("interlayer-rows", count(2)),
            pair("interlayer-weight", number(7.0)),
            pair("self-links", count(1)),
            pair("repeated-rows", count(2)),
        ])
    );
    assert_eq!(report(&mut m, "count turtles"), count(7));
    assert_eq!(report(&mut m, "count gifts"), count(2));
    assert_eq!(report(&mut m, "count helps"), count(2));
    // A row that repeats a link adds its weight; a row of four numbers weighs 1.
    assert_eq!(report(&mut m, "[ weight ] of gift 1 2"), number(3.0));
    assert_eq!(report(&mut m, "[ weight ] of gift 2 1"), number(4.0));
    assert_eq!(report(&mut m, "[ weight ] of help 3 4"), number(3.0));
    assert_eq!(report(&mut m, "[ weight ] of help 1 6"), number(1.0));

    // The context over the nodes 1 to 6 writes the same network back, layer by layer in link
    // order.
    run(
        &mut m,
        "multiplex:set-context (turtles with [ who >= 1 ]) [\"gifts\" \"helps\"] \
         multiplex:export-edgelist \"back.edges\"",
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("back.edges")).unwrap(),
        "1 1 2 1 3\n2 1 1 1 4\n1 2 6 2 1\n3 2 4 2 3\n"
    );
    // An undirected link counts both ways.
    assert_eq!(
        report(&mut m, "[ multiplex:strengths \"out\" ] of turtle 4"),
        numbers([0.0, 3.0])
    );
    assert_eq!(
        report(&mut m, "[ multiplex:layer-count \"any\" ] of turtle 1"),
        count(2)
    );

    // What can't be read is refused before anything is made.
    let turtles = report(&mut m, "count turtles");
    assert_eq!(
        stopped(
            &mut m,
            "multiplex:import-edgelist \"small.edges\" [[1 \"gifts\"]]"
        ),
        "Extension exception: the file has a layer 2 that the map gives no breed"
    );
    run(&mut m, "ask turtle 3 [ die ]");
    assert_eq!(
        stopped(
            &mut m,
            "multiplex:import-edgelist \"small.edges\" [[1 \"gifts\"] [2 \"helps\"]]"
        ),
        "Extension exception: the file has a node 3, and turtle 3 has died"
    );
    assert_eq!(
        stopped(
            &mut m,
            "multiplex:import-edgelist \"small.edges\" [[1 \"gifts\"] [2 \"links\"]]"
        ),
        "Extension exception: \"links\" is not a link breed"
    );
    assert!(
        stopped(&mut m, "multiplex:import-edgelist \"none.edges\" []").contains("can't be read")
    );
    assert_eq!(
        report(&mut m, "count turtles"),
        Tree::Number(turtles_less_one(&turtles))
    );
    // A weight variable that can't hold a weight, and links of no breed in the model: refused
    // with no turtle made.
    let mut m = model(&[SMALL], &folder);
    run(&mut m, "multiplex:set-weight \"shape\"");
    assert_eq!(
        stopped(
            &mut m,
            "multiplex:import-edgelist \"small.edges\" [[1 \"gifts\"] [2 \"helps\"]]"
        ),
        "Extension exception: the weight variable shape can't hold a weight"
    );
    assert_eq!(report(&mut m, "count turtles"), count(0));
    run(
        &mut m,
        "multiplex:set-weight \"weight\" crt 2 ask turtle 0 [ create-link-with turtle 1 ]",
    );
    assert!(
        stopped(
            &mut m,
            "multiplex:import-edgelist \"small.edges\" [[1 \"gifts\"] [2 \"helps\"]]"
        )
        .starts_with("Extension exception: the model has links of no breed")
    );
    assert_eq!(report(&mut m, "count turtles"), count(2));
}

/// One fewer than a count: the turtle that died.
fn turtles_less_one(count: &Tree) -> u64 {
    match count {
        Tree::Number(bits) => (f64::from_bits(*bits) - 1.0).to_bits(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_the_extension_refuses() {
    let folder = scratch("refused");
    let mut m = model(&[SMALL], &folder);
    for reporter in [
        "multiplex:layers",
        "multiplex:interconnectedness",
        "multiplex:rank-nodes \"degree\"",
        "multiplex:robustness-curve \"nodes\" \"random\" [0 1] 1",
    ] {
        assert_eq!(
            refused(&mut m, reporter),
            "Extension exception: multiplex:set-context has not been run",
            "{reporter}"
        );
    }
    assert_eq!(
        refused(&mut m, "multiplex:import-report"),
        "Extension exception: multiplex:import-edgelist has not been run"
    );
    // Without a context the settings that are the extension's own are still there.
    assert_eq!(
        report(&mut m, "multiplex:info"),
        list([
            list([text("weight"), text("weight")]),
            list([text("implementation"), text("native")]),
        ])
    );
    run(&mut m, "crt 4");
    assert_eq!(
        stopped(
            &mut m,
            "multiplex:set-context turtles [\"gifts\" \"turtles\"]"
        ),
        "Extension exception: \"turtles\" is not a link breed"
    );
    assert_eq!(
        stopped(
            &mut m,
            "multiplex:set-context turtles [\"gifts\" \"GIFTS\"]"
        ),
        "Extension exception: the layer \"GIFTS\" is named twice"
    );
    assert!(
        stopped(&mut m, "multiplex:set-context links [\"gifts\"]")
            .contains("expects a turtleset and a list of link breed names")
    );
    run(
        &mut m,
        "multiplex:set-context turtles [\"gifts\" \"helps\"]",
    );
    // No node is in two layers: the interconnectedness is 0, and nothing is relative to it.
    assert_eq!(report(&mut m, "multiplex:interconnectedness"), number(0.0));
    assert!(
        refused(&mut m, "multiplex:relative-interconnectedness")
            .starts_with("Extension exception: ")
    );
    assert_eq!(
        refused(&mut m, "multiplex:layer-overlap \"gifts\" \"trades\""),
        "Extension exception: \"trades\" is not a layer of the context"
    );
    assert_eq!(
        refused(&mut m, "multiplex:groups \"relation\""),
        "Extension exception: no layer has an attribute \"relation\""
    );
    assert!(
        refused(&mut m, "[ multiplex:degree \"up\" ] of turtle 0")
            .starts_with("Extension exception: a direction is \"in\", \"out\" or \"any\"")
    );
    assert!(
        stopped(&mut m, "multiplex:set-cascade \"flood\"")
            .starts_with("Extension exception: a cascade is ")
    );
    assert!(
        refused(
            &mut m,
            "multiplex:robustness-curve \"nodes\" \"random\" [0 0.5 1] 1"
        )
        .starts_with("Extension exception: no node is in two layers")
    );
    assert_eq!(
        refused(
            &mut m,
            "multiplex:robustness-curve \"nodes\" \"random\" [0.5] 1000000000"
        ),
        "Extension exception: the number of runs is a whole number up to 1000000, not 1000000000"
    );
    assert_eq!(
        refused(
            &mut m,
            "multiplex:robustness-curve \"nodes\" [\"gifts\"] [0.5] 1"
        ),
        "Extension exception: an order of nodes is a list of turtles"
    );
    // A node reporter is a turtle's.
    assert!(m.report("multiplex:degree \"any\"").is_err());
}

// ---- Baggio et al. (2016) from NetLogo code ---------------------------------------------------

/// The largest difference from a curve of Fig. 3 at its vertices (as the crate's test takes
/// it): a vertex at fraction x is compared with our value at the nearest whole count.
fn worst(points: &[(f64, f64)], ours: &[f64], units: usize) -> f64 {
    points
        .iter()
        .map(|&(x, y)| {
            let count = ((x * units as f64 + 0.5).floor() as usize).min(ours.len() - 1);
            (ours[count] - y).abs()
        })
        .fold(0.0, f64::max)
}

#[test]
fn baggio_et_al_from_netlogo_code_gives_the_crates_numbers() {
    let Some(folder) = alaska::folder() else {
        println!(
            "skipped: {} is not set. It names a folder with the three .edges files of \
             github.com/manlius/Alaska at commit {}.",
            alaska::ENVIRONMENT,
            alaska::COMMIT
        );
        return;
    };
    let replication =
        std::fs::read_to_string(repository().join("corpus/multiplex/alaska/replication.nls"))
            .unwrap();
    // What the crate's own replication found for each file (`tests/alaska.rs` there).
    let repeated = [29, 38, 14];
    let interlayer = [34846, 18814, 18600];
    let relation_tail = [0.00015, 0.004, 0.002];
    for (place, community) in alaska::COMMUNITIES.iter().enumerate() {
        let name = community.name;
        let network = community.load(&folder).unwrap_or_else(|e| panic!("{e}"));
        let net = &network.net;
        let key = community.key();
        let code = declarations(&key);
        let mut m = model(&[&code, &replication], &folder);
        let attributes: Vec<String> = key
            .layers
            .iter()
            .map(|l| format!("[{} {}]", quoted(&l.name), attribute_pairs(&l.attributes)))
            .collect();
        run(
            &mut m,
            &format!(
                "load-community {} {} [{}]",
                quoted(community.file),
                layer_map(&key),
                attributes.join(" ")
            ),
        );

        // What the file holds, as the import found it.
        let within = network
            .list
            .rows
            .iter()
            .filter(|r| !r.is_interlayer())
            .count();
        let value = |m: &mut Model, name: &str| report(m, &format!("import-value \"{name}\""));
        assert_eq!(
            value(&mut m, "rows"),
            count(network.list.rows.len()),
            "{name}"
        );
        assert_eq!(
            value(&mut m, "links"),
            count(within - repeated[place]),
            "{name}"
        );
        assert_eq!(
            value(&mut m, "repeated-rows"),
            count(repeated[place]),
            "{name}"
        );
        assert_eq!(value(&mut m, "self-links"), count(0), "{name}");
        assert_eq!(
            value(&mut m, "turtles"),
            count(community.nodes + 1),
            "{name}"
        );
        assert_eq!(
            value(&mut m, "interlayer-rows"),
            count(interlayer[place]),
            "{name}"
        );
        let between = network.list.interlayer()[0].weight;
        assert_eq!(
            value(&mut m, "interlayer-weight"),
            number(between),
            "{name}"
        );
        // The rows between layers are the pairs of layers a node is in: equation 2's sum.
        assert_eq!(
            report(&mut m, "interlayer-links"),
            count(interlayer[place]),
            "{name}"
        );
        assert_eq!(
            report(&mut m, "multiplex:interconnectedness"),
            number(net.interconnectedness()),
            "{name}"
        );
        assert_eq!(
            report(&mut m, "length nodes"),
            count(community.nodes),
            "{name}"
        );

        // The crate's curve for an order of groups, under the article's rule.
        let groups = |attribute: &str, order: &[String]| -> Vec<f64> {
            let mut experiment = Experiment::with_rules(net, Cascade::None, Direction::Any);
            let mut values = vec![experiment.relative_interconnectedness()];
            for value in order {
                experiment.remove_group(attribute, value);
                values.push(experiment.relative_interconnectedness());
            }
            values
        };

        // Fig. 3: relations and species, the groups with the most nodes first.
        for (attribute, unit, tolerance) in [
            ("relation", "relations", relation_tail[place]),
            ("resource", "resources", 0.00015),
        ] {
            let order = net.rank_groups(attribute, Criterion::NodeCount).unwrap();
            assert_eq!(
                report(
                    &mut m,
                    &format!("multiplex:rank-groups \"{attribute}\" \"node-count\"")
                ),
                texts(&order),
                "{name} {attribute}"
            );
            let ours = report(&mut m, &format!("targeted-groups \"{attribute}\""));
            assert_eq!(
                ours,
                numbers(groups(attribute, &order)),
                "{name} {attribute}"
            );
            let figure = alaska::fig3_curve(name, unit, true);
            assert_eq!(figure.points.len(), order.len() + 1, "{name} {attribute}");
            assert!(
                worst(&figure.points, &plain(&ours), order.len()) <= tolerance,
                "{name} {attribute}"
            );
        }

        // Fig. 3, bottom row: the species of each category.
        for category in ["terrestrial", "marine", "riverine"] {
            let order: Vec<String> = net
                .rank_groups("resource", Criterion::NodeCount)
                .unwrap()
                .into_iter()
                .filter(|species| {
                    let layers = net.layers_where("resource", species).unwrap();
                    net.layers()[layers[0]].attribute("category") == Some(category)
                })
                .collect();
            assert_eq!(
                report(&mut m, &format!("species-of \"{category}\"")),
                texts(&order),
                "{name} {category}"
            );
            assert_eq!(
                report(&mut m, &format!("targeted-category \"{category}\"")),
                numbers(groups("resource", &order)),
                "{name} {category}"
            );
        }

        // Fig. 3: households, from the most productive down. The order is worked out in
        // NetLogo code and is the crate's, node for node.
        let order = network.most_productive();
        assert_eq!(
            report(&mut m, "most-productive"),
            list(order.iter().map(|&i| Tree::Turtle(net.who()[i] as u32))),
            "{name}"
        );
        let mut experiment = Experiment::with_rules(net, Cascade::None, Direction::Any);
        let mut theirs = vec![experiment.relative_interconnectedness()];
        for &node in &order {
            experiment.remove_node(node);
            theirs.push(experiment.relative_interconnectedness());
        }
        let ours = report(&mut m, "targeted-households");
        assert_eq!(ours, numbers(theirs), "{name}");
        let figure = alaska::fig3_curve(name, "households", true);
        assert!(
            worst(&figure.points, &plain(&ours), net.nodes()) <= 0.00015,
            "{name}"
        );

        // The random curves: the model's generator, seeded, makes the crate's draws.
        let steps: Vec<f64> = (0..=10).map(|i| i as f64 / 10.0).collect();
        let theirs = net
            .robustness_curve_by(
                Cascade::None,
                Direction::Any,
                &Unit::Nodes,
                &Targeting::Random,
                &steps,
                200,
                &mut MersenneTwister::new(2016),
            )
            .unwrap();
        run(&mut m, "random-seed 2016");
        assert_eq!(
            report(&mut m, "random-households 10 200"),
            list(theirs.iter().map(|p| numbers([p.fraction, p.mean, p.sd]))),
            "{name}"
        );
        // Under the article's rule random household loss is a straight line.
        for point in &theirs {
            assert!((point.mean - (1.0 - point.fraction)).abs() < 0.03, "{name}");
        }
        let relations = net.groups("relation").unwrap().len();
        let steps: Vec<f64> = (0..=relations)
            .map(|i| i as f64 / relations as f64)
            .collect();
        let theirs = net
            .robustness_curve_by(
                Cascade::None,
                Direction::Any,
                &Unit::Groups("relation".to_string()),
                &Targeting::Random,
                &steps,
                100,
                &mut MersenneTwister::new(7),
            )
            .unwrap();
        run(&mut m, "random-seed 7");
        assert_eq!(
            report(&mut m, "random-groups \"relation\" 100"),
            list(theirs.iter().map(|p| numbers([p.fraction, p.mean, p.sd]))),
            "{name}"
        );
        // Nothing the curves did touched the model.
        assert_eq!(m.world().link_count(), within - repeated[place], "{name}");
        println!(
            "{name}: {} nodes, {} layers, {} links; Fig. 3's targeted curves from NetLogo code \
             are the crate's to the bit",
            community.nodes,
            community.layers,
            within - repeated[place]
        );
    }
}
