//! `<breeds>-on` a set of turtles, for each way of writing the set and each use of what it
//! reports. NetLogo has a patch's turtles once for each of the set's turtles on it when the set
//! is written as `turtles`, a breed, `with`, `other`, `turtles-here`, `in-radius` and some
//! others, and once when it comes from a variable, `turtle-set`, `n-of` and the rest
//! (`src/compile/rewrite.rs`).
//!
//! `data/breeds_on.nls` is the model. Each line of `data/breeds_on_netlogo.tsv` is commands to
//! run after its `setup`, a tab, and what NetLogo 7.0.4 then had in `out` and `log-out`, with
//! its next random number (recorded 2026-12-22).

mod common;

use std::sync::Arc;

use common::with_big_stack;
use logos_engine_native::{Interface, Model, Topology, Value};
use logos_syntax::{Language, builtin};

const MODEL: &str = include_str!("data/breeds_on.nls");
const CASES: &str = include_str!("data/breeds_on_netlogo.tsv");

fn model(language: &Arc<Language>, code: &str) -> Model {
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    Model::new(language.clone(), &[code], &interface, topology, 0)
        .unwrap_or_else(|e| panic!("the code doesn't compile: {e}"))
}

/// What `commands` leave, as NetLogo prints it.
fn left(m: &mut Model, commands: &str) -> String {
    if let Err(e) = m.run(commands) {
        return format!("error: {e}");
    }
    match m.report("(word out)") {
        Ok(Value::String(s)) => s.to_string(),
        other => format!("{other:?}"),
    }
}

#[test]
fn breeds_on_a_set_repeats_agents_where_netlogo_does() {
    with_big_stack(|| {
        let table = builtin::with_extensions(common::table());
        let language = Arc::new(Language::from_table(&table).unwrap());
        let cases: Vec<(&str, &str)> = CASES
            .lines()
            .map(|l| l.split_once('\t').expect("commands, a tab and an answer"))
            .collect();
        let whole = |body: &str| {
            format!("random-seed 7 setup {body} set out (list out log-out random 1000000)")
        };
        // Each case as a procedure of the model, and as typed in the command center.
        let mut code = MODEL.to_string();
        for (i, (body, _)) in cases.iter().enumerate() {
            code += &format!("to case-{i}\n  {}\nend\n", whole(body));
        }
        let mut in_code = model(&language, &code);
        let mut typed = model(&language, MODEL);
        let mut wrong = Vec::new();
        for (i, (body, want)) in cases.iter().enumerate() {
            for got in [
                left(&mut in_code, &format!("case-{i}")),
                left(&mut typed, &whole(body)),
            ] {
                if got != *want {
                    wrong.push(format!("{body}\n   NetLogo: {want}\n   native:  {got}"));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{} of {} answers differ:\n{}",
            wrong.len(),
            2 * cases.len(),
            wrong.join("\n")
        );
    });
}
