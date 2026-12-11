//! Names a `let`, a procedure input or an anonymous procedure's argument can't take: the
//! native engine refuses each case of `logos-syntax/tests/cases/name_clashes.rs` with NetLogo
//! 7.0.4's message, and compiles the legal look-alikes. The same table is checked against
//! NetLogo itself by `logos-syntax`'s `name_clashes` test (`--ignored`).

use std::sync::Arc;

use logos_engine_native::{Interface, Model, Topology, Value};
use logos_syntax::{Language, builtin};

// One table of cases for both crates' tests, so the engine and the NetLogo check can't drift apart.
#[path = "../../logos-syntax/tests/cases/name_clashes.rs"]
mod cases;

use cases::{CASES, program};

fn language() -> Arc<Language> {
    Arc::new(Language::from_table(&builtin::with_extensions(builtin::table())).unwrap())
}

#[test]
fn the_native_engine_refuses_the_names_netlogo_refuses() {
    let lang = language();
    let wrong: Vec<String> = CASES
        .iter()
        .filter_map(|c| {
            let interface = Interface {
                globals: c
                    .widgets
                    .iter()
                    .map(|w| (w.to_string(), Value::Number(0.0)))
                    .collect(),
                plots: Vec::new(),
            };
            let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
            let code = program(c);
            let got = Model::new(lang.clone(), &[code.as_str()], &interface, topology, 0)
                .err()
                .map(|e| e.to_string());
            let ok = match (&got, c.message) {
                (None, None) => true,
                (Some(got), Some(message)) => got.starts_with(message),
                _ => false,
            };
            (!ok).then(|| format!("{}: native says {got:?}, NetLogo {:?}", c.label, c.message))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
