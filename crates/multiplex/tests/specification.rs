//! `multiplex/primitives.toml`, the extension's specification, against the crate and the design
//! note.

use std::collections::BTreeMap;
use std::path::PathBuf;

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The `[[primitive]]` tables of the file, each as its keys and values. The file keeps to one
/// `key = value` per line, which is all this reads; strings come back without their quotes.
fn primitives() -> Vec<BTreeMap<String, String>> {
    let text = std::fs::read_to_string(repository().join("multiplex/primitives.toml"))
        .expect("multiplex/primitives.toml is in the repository");
    let mut tables: Vec<BTreeMap<String, String>> = Vec::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            inside = line == "[[primitive]]";
            if inside {
                tables.push(BTreeMap::new());
            }
            continue;
        }
        let (key, value) = line
            .split_once(" = ")
            .unwrap_or_else(|| panic!("not `key = value`: {line}"));
        if inside {
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            let table = tables.last_mut().expect("a table is open");
            assert!(
                table.insert(key.to_string(), value.to_string()).is_none(),
                "{key} twice in one primitive"
            );
        }
    }
    tables
}

#[test]
fn every_primitive_is_fully_described() {
    let tables = primitives();
    assert!(tables.len() >= 30, "{} primitives", tables.len());
    let mut names = Vec::new();
    for table in &tables {
        let name = &table["name"];
        assert!(name.starts_with("multiplex:"), "{name}");
        for key in [
            "group", "kind", "inputs", "method", "source", "stage", "native", "engine", "java",
            "nls", "plain", "level-1", "level-2", "level-3", "level-4",
        ] {
            assert!(table.contains_key(key), "{name} has no {key}");
        }
        assert!(
            ["context", "node", "pair", "network", "experiment"].contains(&table["group"].as_str()),
            "{name}"
        );
        assert!(
            ["done", "planned"].contains(&table["native"].as_str()),
            "{name}"
        );
        assert!(
            ["done", "planned"].contains(&table["engine"].as_str()),
            "{name}"
        );
        assert_eq!(table["java"], "planned", "{name}");
        assert!(["planned", "no"].contains(&table["nls"].as_str()), "{name}");
        assert!(["done", "no"].contains(&table["plain"].as_str()), "{name}");
        assert_eq!(table["level-1"], "bits", "{name}");
        match table["kind"].as_str() {
            "reporter" => {
                assert!(table.contains_key("reports"), "{name} reports nothing");
                // A reporter says what it does to the model: nothing, or a draw from the
                // generator. A reporter that changes the model is a command.
                assert!(
                    ["none", "rng", "reads-files"]
                        .contains(&table.get("effects").map(String::as_str).unwrap_or("")),
                    "{name} is a reporter with no `effects` of \"none\", \"rng\" or \"reads-files\""
                );
            }
            "command" => {
                assert!(!table.contains_key("reports"), "{name}");
                assert!(!table.contains_key("effects"), "{name} is a command");
            }
            other => panic!("{name} is a {other}"),
        }
        // A primitive the generated NetLogo code lacks has no level 2 (plain NetLogo) to meet.
        if table["nls"] == "no" {
            assert_eq!(table["level-2"], "none", "{name}");
        }
        // A node reporter has an observer form, and only a node reporter.
        assert_eq!(table.contains_key("of"), table["group"] == "node", "{name}");
        if let Some(of) = table.get("of") {
            assert_eq!(of, &format!("{name}-of"));
        }
        names.push(name.clone());
    }
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "a primitive is listed twice");
}

/// The plain-NetLogo files of the Alaska example (the Hohokam example holds the same measures
/// file, byte for byte: the next test says so). Where the examples are not there the
/// test says so and passes.
#[test]
fn the_plain_files_have_what_the_specification_marks_plain() {
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/alaska-mixed-economies/src");
    if !example.is_dir() {
        eprintln!("the Alaska example is not in this tree: skipped");
        return;
    }
    let code = std::fs::read_to_string(example.join("multiplex-plain.nls")).unwrap()
        + &std::fs::read_to_string(example.join("multiplex-import-plain.nls")).unwrap();
    let native = std::fs::read_to_string(example.join("multiplex-native.nls")).unwrap();
    for table in primitives() {
        let name = table["name"].trim_start_matches("multiplex:").to_string();
        let defined = |text: &str| {
            text.lines().any(|line| {
                line.strip_prefix("to-report mux-")
                    .or_else(|| line.strip_prefix("to mux-"))
                    .is_some_and(|rest| rest.split([' ', '[']).next() == Some(name.as_str()))
            })
        };
        let plain = defined(&code);
        assert_eq!(
            plain,
            table["plain"] == "done",
            "{name}: the specification says plain = {}",
            table["plain"]
        );
        // The native file calls the extension under the same name, for what the plain file has.
        if plain {
            assert!(defined(&native), "{name} is not in the native file");
        }
    }
}

/// A shipped example holds its own copy of every file it includes, so the measures file is in
/// two examples; they must not drift apart.
#[test]
fn the_two_examples_hold_the_same_plain_measures_file() {
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    if !examples.join("alaska-mixed-economies").is_dir()
        || !examples.join("hohokam-irrigation").is_dir()
    {
        eprintln!("the two examples are not both in this tree: skipped");
        return;
    }
    let read = |example: &str| {
        std::fs::read(examples.join(example).join("src/multiplex-plain.nls")).unwrap()
    };
    assert!(
        read("alaska-mixed-economies") == read("hohokam-irrigation"),
        "examples/*/src/multiplex-plain.nls differ: copy the Alaska one over the Hohokam one"
    );
}

#[test]
fn the_crate_implements_what_the_specification_marks_done() {
    let done: Vec<(String, String)> = primitives()
        .into_iter()
        .filter(|table| table["native"] == "done")
        .map(|table| {
            let rust = table
                .get("rust")
                .unwrap_or_else(|| panic!("{} is done but names no function", table["name"]));
            (table["name"].clone(), rust.clone())
        })
        // The engine's own primitives have no function here.
        .filter(|(_, rust)| rust != "engine")
        .collect();
    let mut implemented: Vec<(String, String)> = multiplex::PRIMITIVES
        .iter()
        .map(|(name, rust)| (name.to_string(), rust.to_string()))
        .collect();
    // The file is in the design's order; the crate's table need not be.
    let mut listed = done.clone();
    listed.sort();
    implemented.sort();
    assert_eq!(
        listed, implemented,
        "multiplex/primitives.toml and multiplex::PRIMITIVES"
    );
    for table in primitives() {
        if table["native"] == "planned" {
            assert!(
                !table.contains_key("rust"),
                "{} is planned but names a function",
                table["name"]
            );
        }
    }
    // Each function named is a public function of the module named.
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    for (name, rust) in &implemented {
        // `module::function`, or `module::Type::method`.
        let (module, path) = rust.split_once("::").expect("module::function");
        let function = path.rsplit("::").next().expect("a name");
        let text = std::fs::read_to_string(source.join(format!("{module}.rs"))).unwrap();
        assert!(
            text.contains(&format!("pub fn {function}("))
                || text.contains(&format!("pub fn {function}<")),
            "{name}: no {rust}"
        );
        if let Some((kind, _)) = path.split_once("::") {
            assert!(
                text.contains(&format!("impl {kind} ")) || text.contains(&format!("impl {kind}<")),
                "{name}: no {rust}"
            );
        }
    }
}

#[test]
fn the_closed_form_cases_named_are_the_crates() {
    let source =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/synthetic.rs"))
            .unwrap();
    for table in primitives() {
        for case in table["level-3"].split(", ") {
            if case != "none" {
                assert!(
                    source.contains(&format!("pub fn {case}(")),
                    "{}: no test network {case}",
                    table["name"]
                );
            }
        }
    }
}

#[test]
fn the_design_note_lists_the_same_primitives() {
    // Every primitive of the design's tables (section 3) is in the specification. The
    // specification has three more, which the design's text calls for without naming: the
    // activity direction (sections 3.1 and 6.3), the tie method (section 3.4) and the report
    // of what an import did not make (section 3.2: such rows "are reported, not created").
    let Ok(design) = std::fs::read_to_string(repository().join("docs/multiplex-design.md")) else {
        println!("skipped: docs/multiplex-design.md is not in this tree");
        return;
    };
    let names: Vec<String> = primitives()
        .into_iter()
        .map(|t| t["name"].clone())
        .collect();
    let mut in_design = Vec::new();
    for line in design
        .lines()
        .filter(|line| line.starts_with("| `multiplex:"))
    {
        let name = line[3..]
            .split([' ', '`'])
            .next()
            .expect("a primitive's name");
        assert!(
            names.iter().any(|n| n == name),
            "{name} is in the design but not in the specification"
        );
        in_design.push(name.to_string());
    }
    let added: Vec<&String> = names.iter().filter(|n| !in_design.contains(n)).collect();
    assert_eq!(
        added,
        [
            "multiplex:set-activity",
            "multiplex:set-correlation-method",
            "multiplex:import-report"
        ]
    );
}
