//! The worked example of `docs/multilayer-networks.md`, run: the page's first code block is the
//! model, and every line of its second and third blocks that ends in `;; => answer` is a
//! reporter whose answer must be the one printed. A command line in those blocks is run, in
//! order, between the reporters.

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use logos_engine_native::{Interface, Model, Topology, Value};
use logos_syntax::Language;

fn page() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/multilayer-networks.md");
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

/// The text of each ```netlogo block, in order.
fn blocks(page: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = page;
    while let Some(start) = rest.find("```netlogo\n") {
        let after = &rest[start + "```netlogo\n".len()..];
        let end = after.find("```").expect("an unclosed block");
        found.push(after[..end].to_string());
        rest = &after[end + 3..];
    }
    found
}

/// A value as NetLogo prints it inside a list or on its own; numbers to three places.
fn show(value: &Value) -> String {
    match value {
        Value::Number(n) => {
            let rounded = (n * 1000.0).round() / 1000.0;
            format!("{rounded}")
        }
        Value::String(s) => format!("\"{s}\""),
        Value::Boolean(b) => b.to_string(),
        Value::Turtle(who) => format!("(turtle {})", who.0),
        Value::List(items) => {
            let parts: Vec<String> = items.iter().map(show).collect();
            format!("[{}]", parts.join(" "))
        }
        other => format!("{other:?}"),
    }
}

#[test]
fn the_guides_example_gives_the_printed_answers() {
    let page = page();
    let blocks = blocks(&page);
    assert_eq!(blocks.len(), 3, "the page has three NetLogo blocks");

    let language = Arc::new(
        Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap(),
    );
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    let mut model = Model::new(language, &[blocks[0].as_str()], &interface, topology, 0)
        .unwrap_or_else(|e| panic!("the page's model doesn't compile: {e}"));
    model.run("setup").unwrap();

    let mut checked = 0;
    for block in &blocks[1..] {
        for line in block.lines().filter(|l| !l.trim().is_empty()) {
            match line.split_once(";; =>") {
                Some((code, answer)) => {
                    let got = show(
                        &model
                            .report(code.trim())
                            .unwrap_or_else(|e| panic!("{}: {e}", code.trim())),
                    );
                    assert_eq!(got, answer.trim(), "{}", code.trim());
                    checked += 1;
                }
                None => {
                    let _ = model
                        .run(line.trim())
                        .unwrap_or_else(|e| panic!("{}: {e}", line.trim()));
                }
            }
        }
    }
    assert!(checked >= 15, "only {checked} answers were checked");
}
