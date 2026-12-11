//! Primitives work their inputs out in NetLogo 7.0.4's order, which shows when inputs draw
//! random numbers: left to right for nearly all, but `member?` and `position` take their list
//! first (`src/prims/lists.rs`, `src/closure.rs`). `tests/data/argument_order.nls` is a probe of
//! 51 reporters whose inputs draw, each under 4 seeds, with the next `random 1000` after it;
//! `argument_order_netlogo.txt` is what NetLogo 7.0.4 reported (headless, an 11 by 11 world that
//! wraps, measured as a black box 2026-11-17). `item`, `replace-item`, `insert-item` and
//! `remove-item` worked out their list before their index, and `member?` and `position` their
//! value before their list (Simple Machine Learning).

mod common;

use common::with_big_stack;
use logos_engine_native::{Interface, Model, Topology, Value};

#[test]
fn inputs_are_worked_out_in_netlogos_order() {
    with_big_stack(|| {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
        let code = std::fs::read_to_string(dir.join("argument_order.nls")).unwrap();
        let want = std::fs::read_to_string(dir.join("argument_order_netlogo.txt")).unwrap();
        let topology = Topology::new((-5, 5), (-5, 5), true, true).unwrap();
        let mut m = Model::new(
            common::language(),
            &[&code],
            &Interface::default(),
            topology,
            0,
        )
        .unwrap();
        m.run("setup").unwrap();
        let got = match m.report("(word probe)") {
            Ok(Value::String(s)) => s.to_string(),
            other => panic!("{other:?}"),
        };
        let split = |s: &str| -> Vec<String> {
            s.trim()
                .trim_start_matches('[')
                .split("] [")
                .map(str::to_owned)
                .collect()
        };
        let (got, want) = (split(&got), split(&want));
        assert_eq!(got.len(), want.len());
        let differ: Vec<String> = got
            .iter()
            .zip(&want)
            .filter(|(g, w)| g != w)
            .map(|(g, w)| format!("NetLogo [{w}]\n native [{g}]"))
            .collect();
        assert!(differ.is_empty(), "{}", differ.join("\n"));
    });
}
