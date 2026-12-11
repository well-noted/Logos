//! Tables in `export-world`, as NetLogo 7.0.4's table extension writes them
//! (`src/prims/world_file.rs`, `src/world.rs`): a table is `{{table: N}}` wherever it is held, N
//! counting the tables made since `clear-all` from 0; the EXTENSIONS section lists each table
//! with its contents, a new one first, the list turned round each time it fills three quarters
//! of a capacity that starts at 16 and doubles and that `clear-all` keeps. Recorded from
//! NetLogo 7.0.4 headless as a black box, 2026-11-16.
//!
//! NetLogo also lists tables that nothing holds any more until its garbage collector runs;
//! the native engine drops them at once, so every case here keeps its tables.

mod common;

use std::sync::{Arc, OnceLock};

use common::with_big_stack;
use logos_engine_native::{Interface, Model, Topology};
use logos_syntax::Language;

/// A model with this code, its language having the extensions' primitives, in the blank
/// model's world.
fn blank(code: &str) -> Model {
    static LANGUAGE: OnceLock<Arc<Language>> = OnceLock::new();
    let language = LANGUAGE.get_or_init(|| {
        Arc::new(
            Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap(),
        )
    });
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    Model::new(
        language.clone(),
        &[code],
        &Interface::default(),
        topology,
        0,
    )
    .unwrap_or_else(|e| {
        panic!(
            "the code doesn't compile: {e}
{code}"
        )
    })
}

/// The world file as text with \n line ends. The engine ends its lines the way NetLogo does on
/// the machine it runs on (CRLF on Windows), and these cases are about the sections, not that.
fn world(m: &mut Model) -> String {
    m.world_file().replace("\r\n", "\n")
}

fn section<'a>(file: &'a str, name: &str, next: Option<&str>) -> &'a str {
    let at = file.find(&format!("\"{name}\"\n")).expect("the section");
    let rest = &file[at..];
    match next {
        Some(n) => &rest[..rest.find(&format!("\"{n}\"\n")).expect("the next section")],
        None => rest,
    }
}

/// The values row of GLOBALS from the first user global on (after `ticks`).
fn user_globals(file: &str) -> Vec<String> {
    let globals = section(file, "GLOBALS", Some("TURTLES"));
    let row = globals.lines().nth(2).expect("the values");
    // Split the CSV row: fields are quoted, quotes inside doubled.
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

#[test]
fn tables_are_written_by_number() {
    with_big_stack(|| {
        let mut m = blank(
            "extensions [ table ]
globals [ l t t2 tt ]
turtles-own [ mine ]
to setup
  ca
  set t table:make
  table:put t \"a\" 1
  table:put t 2 [ 3 4 ]
  set t2 table:make
  set tt table:make
  table:put tt \"inner\" t
  set l (list 1 t2)
  crt 1 [ set mine t ]
end",
        );
        m.run("setup").unwrap();
        let file = world(&mut m);
        // NetLogo writes the globals in its own order; these are this model's, l to tt.
        assert_eq!(
            user_globals(&file),
            [
                "[1 {{table: 1}}]",
                "{{table: 0}}",
                "{{table: 1}}",
                "{{table: 2}}"
            ]
        );
        let turtles = section(&file, "TURTLES", Some("PATCHES"));
        assert!(
            turtles
                .lines()
                .nth(2)
                .unwrap()
                .ends_with(",\"{{table: 0}}\"")
        );
        assert_eq!(
            section(&file, "EXTENSIONS", None),
            "\"EXTENSIONS\"\n\n\"table\"\n\
             \"{{table: 2: [[\"\"inner\"\" {{table: 0}}]]}}\"\n\
             \"{{table: 1: []}}\"\n\
             \"{{table: 0: [[\"\"a\"\" 1] [2 [3 4]]]}}\"\n\n"
        );
    });
}

#[test]
fn agents_and_strings_in_a_table() {
    with_big_stack(|| {
        let mut m = blank(
            "extensions [ table ]
globals [ a ]
to setup
  ca
  crt 2
  set a table:make
  table:put a \"q\\\"uote\" turtle 1
  table:put a 5 (list patch 0 0 nobody \"s\")
end",
        );
        m.run("ca").unwrap();
        assert_eq!(
            section(&world(&mut m), "EXTENSIONS", None),
            "\"EXTENSIONS\"\n\n"
        );
        m.run("setup").unwrap();
        assert_eq!(
            section(&world(&mut m), "EXTENSIONS", None),
            "\"EXTENSIONS\"\n\n\"table\"\n\
             \"{{table: 0: [[\"\"q\\\"\"uote\"\" {turtle 1}] [5 [{patch 0 0} nobody \"\"s\"\"]]]}}\"\n\n"
        );
    });
}

/// For 1 to 40 tables made after `clear-all`, the numbers in the order NetLogo wrote them: new
/// first, turned round when the 12th and the 24th were made (the capacity carried over from the
/// runs before).
#[test]
fn tables_are_listed_in_netlogos_order() {
    with_big_stack(|| {
        let mut m = blank("extensions [ table ]\nglobals [ keep ]");
        for n in 1..=40u64 {
            m.run(&format!("ca set keep n-values {n} [ table:make ]"))
                .unwrap();
            let file = world(&mut m);
            let ids: Vec<u64> = section(&file, "EXTENSIONS", None)
                .lines()
                .filter_map(|l| l.strip_prefix("\"{{table: "))
                .map(|l| l.split(':').next().unwrap().parse().unwrap())
                .collect();
            let want: Vec<u64> = if n == 12 || n == 24 {
                (0..n).collect()
            } else {
                (0..n).rev().collect()
            };
            assert_eq!(ids, want, "{n} tables");
        }
        // In a model's first run: the 12th turns the list round, those after go first.
        let mut m = blank("extensions [ table ]\nglobals [ keep ]");
        m.run("ca set keep n-values 18 [ table:make ]").unwrap();
        let file = world(&mut m);
        let ids: Vec<u64> = section(&file, "EXTENSIONS", None)
            .lines()
            .filter_map(|l| l.strip_prefix("\"{{table: "))
            .map(|l| l.split(':').next().unwrap().parse().unwrap())
            .collect();
        assert_eq!(
            ids,
            [17, 16, 15, 14, 13, 12, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]
        );
    });
}
