//! Arrays in `export-world`, as NetLogo 7.0.4's array extension writes them
//! (`src/prims/world_file.rs`, `src/world.rs`): an array is `{{array: N}}` wherever it is held,
//! N counting the arrays made since `clear-all` from 0; the EXTENSIONS section lists each with
//! its contents (`{{array: N: item item ...}}`, an empty one `{{array: N: }}`), and the
//! extensions' blocks come in the order the model's `extensions` names them. Recorded from
//! NetLogo 7.0.4 headless as a black box, 2026-11-23.
//!
//! NetLogo lists the arrays in an order that follows the JVM's identity hashes: the same
//! commands gave 1 3 0 2 and then 1 3 2 0 within one JVM. That can't be followed, so the array
//! block is compared here as a set of rows, as the equality comparison compares it; native
//! writes the arrays in the order they were made.

mod common;

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use common::with_big_stack;
use logos_engine_native::{Interface, Model, Topology};
use logos_syntax::Language;

fn blank(code: &str) -> Model {
    static LANGUAGE: OnceLock<Arc<Language>> = OnceLock::new();
    let language = LANGUAGE.get_or_init(|| {
        Arc::new(
            Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap(),
        )
    });
    let topology = Topology::new((-25, 25), (-4, 4), true, false).unwrap();
    Model::new(
        language.clone(),
        &[code],
        &Interface::default(),
        topology,
        0,
    )
    .unwrap_or_else(|e| panic!("the code doesn't compile: {e}\n{code}"))
}

/// The values row of GLOBALS from the first user global on, each field unquoted.
fn user_globals(file: &str) -> Vec<String> {
    let at = file.find("\"GLOBALS\"\n").expect("GLOBALS");
    let row = file[at..].lines().nth(2).expect("the values");
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = row.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    fields.push(field);
    fields[9..].to_vec()
}

/// The EXTENSIONS section as blocks: each block's name and its rows, as written.
fn blocks(file: &str) -> Vec<(String, Vec<String>)> {
    let at = file.find("\"EXTENSIONS\"\n").expect("EXTENSIONS");
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut open = false;
    for line in file[at..].lines().skip(1) {
        if line.is_empty() {
            open = false;
        } else if !open {
            out.push((line.to_owned(), Vec::new()));
            open = true;
        } else if let Some(b) = out.last_mut() {
            b.1.push(line.to_owned());
        }
    }
    out
}

fn set(rows: &[&str]) -> BTreeSet<String> {
    rows.iter().map(|r| r.to_string()).collect()
}

#[test]
fn arrays_are_written_by_number_in_the_order_extensions_names_them() {
    with_big_stack(|| {
        for (extensions, array_first) in [("table array", false), ("array table", true)] {
            let mut m = blank(&format!(
                "extensions [ {extensions} ]\nglobals [ g h s ]\nto setup\n  clear-all set g array:from-list [1 \"x\" [2 3] true] set h table:make table:put h 1 2 set s (list array:from-list [] g)\nend"
            ));
            m.run("setup").unwrap();
            let file = m.world_file();
            assert_eq!(
                user_globals(&file),
                [
                    "{{array: 0}}",
                    "{{table: 0}}",
                    "[{{array: 1}} {{array: 0}}]"
                ],
                "{extensions}"
            );
            let b = blocks(&file);
            let names: Vec<&str> = b.iter().map(|(n, _)| n.as_str()).collect();
            let want = if array_first {
                ["\"array\"", "\"table\""]
            } else {
                ["\"table\"", "\"array\""]
            };
            assert_eq!(names, want, "{extensions}");
            let rows = |name: &str| -> BTreeSet<String> {
                b.iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, r)| r.iter().cloned().collect())
                    .unwrap_or_default()
            };
            assert_eq!(rows("\"table\""), set(&["\"{{table: 0: [[1 2]]}}\""]));
            assert_eq!(
                rows("\"array\""),
                set(&[
                    "\"{{array: 1: }}\"",
                    "\"{{array: 0: 1 \"\"x\"\" [2 3] true}}\""
                ])
            );
        }
    });
}

#[test]
fn array_numbers_start_again_at_clear_all() {
    with_big_stack(|| {
        let mut m = blank("extensions [ array ]\nglobals [ g ]");
        for _ in 0..2 {
            m.run("clear-all set g n-values 4 [ i -> array:from-list (list i) ]")
                .unwrap();
            let file = m.world_file();
            assert_eq!(
                user_globals(&file),
                ["[{{array: 0}} {{array: 1}} {{array: 2}} {{array: 3}}]"]
            );
            let b = blocks(&file);
            assert_eq!(b.len(), 1);
            assert_eq!(
                b[0].1.iter().cloned().collect::<BTreeSet<_>>(),
                set(&[
                    "\"{{array: 0: 0}}\"",
                    "\"{{array: 1: 1}}\"",
                    "\"{{array: 2: 2}}\"",
                    "\"{{array: 3: 3}}\""
                ])
            );
        }
    });
}
