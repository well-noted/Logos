//! `landscape/primitives.toml`, the extension's specification, against the crate.

use std::collections::BTreeMap;
use std::path::PathBuf;

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The `[[primitive]]` tables of the file, each as its keys and values. The file keeps to one
/// `key = value` per line, which is all this reads; strings come back without their quotes.
fn primitives() -> Vec<BTreeMap<String, String>> {
    let text = std::fs::read_to_string(repository().join("landscape/primitives.toml"))
        .expect("landscape/primitives.toml is in the repository");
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
        assert!(name.starts_with("landscape:"), "{name}");
        for key in [
            "group",
            "kind",
            "inputs",
            "method",
            "stage",
            "native-cpu",
            "native-gpu",
            "java",
            "nls",
            "level-1",
            "level-2",
            "level-3",
        ] {
            assert!(table.contains_key(key), "{name} has no {key}");
        }
        assert!(
            [
                "setup", "terrain", "flow", "cost", "water", "erosion", "world"
            ]
            .contains(&table["group"].as_str())
        );
        assert!(
            // "engine": the native engine's own code, with no function in this crate.
            ["done", "engine", "planned"].contains(&table["native-cpu"].as_str()),
            "{name}"
        );
        assert!(
            ["planned", "no"].contains(&table["native-gpu"].as_str()),
            "{name}"
        );
        assert!(
            ["done", "planned", "no"].contains(&table["nls"].as_str()),
            "{name}"
        );
        assert_eq!(table["level-1"], "bits", "{name}");
        match table["kind"].as_str() {
            "reporter" => assert!(table.contains_key("reports"), "{name} reports nothing"),
            "command" => assert!(!table.contains_key("reports"), "{name}"),
            other => panic!("{name} is a {other}"),
        }
        // A reporter may be asked again and again (a monitor, a plot pen, `with`,
        // `map`, `of`), so it declares what it does besides read, and writes nothing: a
        // primitive that changes anything a model can see is a command.
        match table["kind"].as_str() {
            "reporter" => {
                let effects = table
                    .get("effects")
                    .unwrap_or_else(|| panic!("the reporter {name} has no effects key"));
                assert!(
                    ["none", "reads-files"].contains(&effects.as_str()),
                    "{name}: effects is \"none\" or \"reads-files\", not {effects}"
                );
                assert!(!table.contains_key("writes"), "the reporter {name} writes");
            }
            _ => assert!(
                !table.contains_key("effects"),
                "{name} is a command and has an effects key"
            ),
        }
        // What the generated NetLogo code lacks has no level 2 to meet.
        if table["nls"] == "no" {
            assert_eq!(table["level-2"], "none", "{name}");
        }
        // The plain code that exists meets something: it is "done" only with a level 2.
        if table["nls"] == "done" {
            assert_ne!(table["level-2"], "none", "{name}");
        }
        names.push(name.clone());
    }
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "a primitive is listed twice");
}

#[test]
fn the_crate_implements_what_the_specification_marks_done() {
    let done: Vec<(String, String)> = primitives()
        .into_iter()
        .filter(|table| table["native-cpu"] == "done")
        .map(|table| {
            let rust = table
                .get("rust")
                .unwrap_or_else(|| panic!("{} is done but names no function", table["name"]));
            (table["name"].clone(), rust.clone())
        })
        .collect();
    let implemented: Vec<(String, String)> = logos_landscape::PRIMITIVES
        .iter()
        .map(|(name, rust)| (name.to_string(), rust.to_string()))
        .collect();
    assert_eq!(
        done, implemented,
        "landscape/primitives.toml and logos_landscape::PRIMITIVES"
    );
    for table in primitives() {
        if table["native-cpu"] != "done" {
            assert!(
                !table.contains_key("rust"),
                "{} is not the crate's but names a function",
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
fn the_design_note_names_no_primitive_the_specification_lacks() {
    let Ok(note) = std::fs::read_to_string(repository().join("docs/landscape-design.md")) else {
        println!("skipped: docs/landscape-design.md is not in this tree");
        return;
    };
    let names: Vec<String> = primitives()
        .into_iter()
        .map(|table| table["name"].clone())
        .collect();
    let mut seen = 0;
    for piece in note.split("`landscape:").skip(1) {
        let word: String = piece
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '?')
            .collect();
        if word.is_empty() {
            // "`landscape:` primitives" in running text.
            continue;
        }
        let name = format!("landscape:{word}");
        assert!(
            names.contains(&name),
            "the design note's {name} is not in primitives.toml"
        );
        seen += 1;
    }
    assert!(seen >= 30, "{seen} mentions");
}
