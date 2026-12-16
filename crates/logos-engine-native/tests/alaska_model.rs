//! The Alaska model's importer: the edge-list
//! reader in plain NetLogo (`examples/alaska-mixed-economies/src/multiplex-import-plain.nls`)
//! against `multiplex:import-edgelist`, on the native engine, bit for bit.
//!
//! - A small file with every case (a repeated link, rows between layers, a self-link, a node the
//!   file skips) is read both ways: the same report, the same links and weights, and the same
//!   random numbers after it (each turtle takes a color and a heading).
//! - The three Alaska files are read both ways, the layers' breeds being the generated
//!   `src/alaska-layers.nls`: the same, and the report's counts are those of the replication's
//!   counts. The networks are GPL data outside the
//!   repository: that test reads the folder `LOGOS_ALASKA_DATA` names and passes without it,
//!   saying it was skipped.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use logos_engine_native::{Interface, Model, Topology, Value};
use logos_syntax::Language;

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

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn example() -> PathBuf {
    repository().join("examples/alaska-mixed-economies")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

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

fn stopped(model: &mut Model, commands: &str) -> String {
    match model.run(commands) {
        Ok(_) => panic!("{commands} ran"),
        Err(e) => e.to_string(),
    }
}

fn scratch(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("alaska-model-{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// The importer's two sides: the extension's `multiplex:` calls and the plain file's `mux-` ones,
/// under the same names for the test's commands.
struct Pair {
    extension: Model,
    plain: Model,
}

/// What a model must say for both: its breeds, and the weight.
fn pair(declarations: &str, hooks: &str, folder: &Path) -> Pair {
    let plain_file = read(&example().join("src/multiplex-import-plain.nls"));
    let with_extension =
        format!("extensions [ multiplex ]\nlinks-own [ weight ]\n{declarations}\n{hooks}");
    // The importer's file is a file of its own, as an included file is: its `globals` come
    // before its procedures, whatever the model's procedures were before it.
    let without = format!("links-own [ weight ]\n{declarations}\n{hooks}");
    Pair {
        extension: model(&[&with_extension], folder),
        plain: model(&[&without, &plain_file], folder),
    }
}

impl Pair {
    fn seeded(&mut self, seed: i64) {
        for m in [&mut self.extension, &mut self.plain] {
            run(m, &format!("random-seed {seed}"));
        }
    }

    /// Both arguments are NetLogo code (a string literal, or a call of the model's reporters).
    fn import(&mut self, file: &str, layer_map: &str) {
        run(
            &mut self.extension,
            &format!("multiplex:import-edgelist {file} {layer_map}"),
        );
        run(
            &mut self.plain,
            &format!("mux-import-edgelist {file} {layer_map}"),
        );
    }

    /// The same reporter on both models, which must give the same bits.
    fn same(&mut self, reporter: &str, plain_reporter: &str, what: &str) -> Tree {
        let a = report(&mut self.extension, reporter);
        let b = report(&mut self.plain, plain_reporter);
        assert_eq!(a, b, "{what}");
        a
    }

    /// Everything a import leaves in a model that a model's code could read: the turtles (with
    /// their colors and headings, which come from the generator), every layer's links in order
    /// with their weights, and the generator's next numbers.
    fn same_world(&mut self, layers: &[&str], what: &str) {
        self.same("count turtles", "count turtles", what);
        self.same(
            "map [ t -> [ (list color heading) ] of t ] sort turtles",
            "map [ t -> [ (list color heading) ] of t ] sort turtles",
            what,
        );
        for layer in layers {
            let links = format!(
                "map [ l -> (list ([ who ] of [ end1 ] of l) ([ who ] of [ end2 ] of l) ([ weight ] of l)) ] sort {layer}"
            );
            self.same(&links, &links, &format!("{what}, layer {layer}"));
        }
        self.same(
            "(list random 1000000000 random-float 1)",
            "(list random 1000000000 random-float 1)",
            &format!("{what}: the generator"),
        );
    }
}

// ---- The small file --------------------------------------------------------------------------

const SMALL_BREEDS: &str =
    "directed-link-breed [ gifts gift ]\nundirected-link-breed [ helps help ]";

/// The two procedures the model gives the importer, for the two breeds.
const SMALL_HOOKS: &str = "
to-report mux-layer-link [ layer from-node to-node ]
  if layer = \"gifts\" [ report [ out-gift-to to-node ] of from-node ]
  if layer = \"helps\" [ report [ help-with to-node ] of from-node ]
  error (word \"there is no layer \" layer)
end
to mux-make-layer-link [ layer from-node to-node ]
  if layer = \"gifts\" [ ask from-node [ create-gift-to to-node ] stop ]
  if layer = \"helps\" [ ask from-node [ create-help-with to-node ] stop ]
  error (word \"there is no layer \" layer)
end
";

const SMALL_FILE: &str = "1 1 2 1 2.5\n\
                          1 1 2 1 0.5\n\
                          2 1 1 1 4\n\
                          3 2 4 2 1\n\
                          4 2 3 2 2\n\
                          5 1 5 1 9\n\
                          1 1 1 2 7\n\
                          2 1 2 2 7\n\
                          7 2 1 2 0.1\n";

#[test]
fn the_plain_importer_reads_a_small_file_as_the_extension_does() {
    let folder = scratch("small");
    std::fs::write(folder.join("small.edges"), SMALL_FILE).unwrap();
    let mut p = pair(SMALL_BREEDS, SMALL_HOOKS, &folder);
    p.seeded(7);
    p.import("\"small.edges\"", "[[1 \"gifts\"] [2 \"helps\"]]");
    let report = p.same("multiplex:import-report", "mux-import-report", "the report");
    // rows 9, links 4 (1 to 2, 2 to 1, 3 to 4, 7 to 1), turtles 8 (0 to 7), two rows between
    // layers (both weigh 7), one self-link, two repeated rows.
    let pair_of = |name: &str, n: f64| Tree::List(vec![Tree::Text(name.into()), number(n)]);
    assert_eq!(
        report,
        Tree::List(vec![
            pair_of("rows", 9.0),
            pair_of("links", 4.0),
            pair_of("turtles", 8.0),
            pair_of("interlayer-rows", 2.0),
            pair_of("interlayer-weight", 7.0),
            pair_of("self-links", 1.0),
            pair_of("repeated-rows", 2.0),
        ])
    );
    p.same_world(&["gifts", "helps"], "the small file");
    // A repeated link's weights are added in file order.
    assert_eq!(
        report_of(&mut p.plain, "[ weight ] of gift 1 2"),
        number(3.0)
    );

    // The same refusals, before anything is made: a layer the map lacks, a world that is not
    // empty.
    let mut q = pair(SMALL_BREEDS, SMALL_HOOKS, &folder);
    assert!(
        stopped(
            &mut q.plain,
            "mux-import-edgelist \"small.edges\" [[1 \"gifts\"]]"
        )
        .contains("a layer 2 that the map gives no breed")
    );
    assert_eq!(report_of(&mut q.plain, "count turtles"), number(0.0));
    run(&mut q.plain, "crt 1");
    assert!(
        stopped(
            &mut q.plain,
            "mux-import-edgelist \"small.edges\" [[1 \"gifts\"] [2 \"helps\"]]"
        )
        .contains("the world must be empty")
    );
    assert!(
        stopped(&mut q.plain, "clear-all print mux-import-report").contains("has not been run")
    );
    assert!(
        stopped(
            &mut q.plain,
            "clear-all mux-import-edgelist \"nothing.edges\" []"
        )
        .contains("can't be read")
    );
}

#[test]
fn rows_between_layers_with_different_weights_give_their_mean() {
    let folder = scratch("mean");
    std::fs::write(
        folder.join("mean.edges"),
        "1 1 2 1 1\n1 1 1 2 7\n2 1 2 2 0.1\n2 2 1 2 0.2\n",
    )
    .unwrap();
    let mut p = pair(SMALL_BREEDS, SMALL_HOOKS, &folder);
    p.seeded(3);
    p.import("\"mean.edges\"", "[[1 \"gifts\"] [2 \"helps\"]]");
    let report = p.same("multiplex:import-report", "mux-import-report", "the report");
    let Tree::List(entries) = report else {
        panic!("no report")
    };
    // Two rows between layers (7 and 0.1): the sum in file order over their number.
    let mean = (7.0 + 0.1_f64) / 2.0;
    assert_eq!(
        entries[4],
        Tree::List(vec![Tree::Text("interlayer-weight".into()), number(mean)])
    );
    p.same_world(&["gifts", "helps"], "the mean file");
}

fn report_of(m: &mut Model, reporter: &str) -> Tree {
    report(m, reporter)
}

// ---- The Alaska files ------------------------------------------------------------------------

/// The folder with the three edge files, when `LOGOS_ALASKA_DATA` names one.
fn data() -> Option<PathBuf> {
    let folder = std::env::var_os("LOGOS_ALASKA_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| example().join("data/alaska"));
    folder.is_dir().then_some(folder)
}

#[test]
fn the_plain_importer_reads_the_three_communities_as_the_extension_does() {
    let Some(folder) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let layers = read(&example().join("src/alaska-layers.nls"));
    // The replication's counts: the rows within layers and
    // between them, the nodes with a row (plus turtle 0 and the missing 29), the rows that
    // repeat a link.
    let expected = [
        ("Wainwright", 2694.0, 34846.0, 29.0, 36.0),
        ("Kaktovik", 1815.0, 18814.0, 38.0, 37.0),
        ("Venetie", 1355.0, 18600.0, 14.0, 43.0),
    ];
    for (community, within, between, repeated, layer_count) in expected {
        let mut p = pair("", &layers, &folder);
        p.seeded(2016);
        for m in [&mut p.extension, &mut p.plain] {
            run(m, "clear-all");
        }
        p.import(
            &format!("(alaska-edge-file \"{community}\")"),
            &format!("(alaska-layer-map \"{community}\")"),
        );
        let report = p.same(
            "multiplex:import-report",
            "mux-import-report",
            &format!("{community}: the report"),
        );
        let Tree::List(entries) = &report else {
            panic!("no report")
        };
        let value = |name: &str| -> f64 {
            entries
                .iter()
                .find_map(|entry| match entry {
                    Tree::List(pair) if pair[0] == Tree::Text(name.into()) => match pair[1] {
                        Tree::Number(bits) => Some(f64::from_bits(bits)),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{name} is not in the report"))
        };
        assert_eq!(value("interlayer-rows"), between, "{community}");
        assert_eq!(value("repeated-rows"), repeated, "{community}");
        assert_eq!(
            value("rows") - value("interlayer-rows") - value("self-links"),
            value("links") + value("repeated-rows"),
            "{community}: every row within a layer makes a link or adds to one"
        );
        assert_eq!(
            value("rows") - value("interlayer-rows"),
            within,
            "{community}"
        );
        // The layer breeds, in the key's order, and the world they make.
        let names = report_of(&mut p.plain, &format!("alaska-layer-names \"{community}\""));
        let Tree::List(names) = names else {
            panic!("no layers")
        };
        assert_eq!(names.len() as f64, layer_count, "{community}");
        let names: Vec<String> = names
            .into_iter()
            .map(|n| match n {
                Tree::Text(s) => s,
                other => panic!("{other:?}"),
            })
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        p.same_world(&names, community);
    }
}
