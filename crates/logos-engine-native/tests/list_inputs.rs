//! `list` works its inputs out left to right, each once, and stops at the first that fails,
//! whether the compiled closure (`closure.rs`) or the tree (`prims/lists.rs`) runs it. The suite
//! runs this file in each way (closures, the JIT at once, no JIT, the tree); the answers here
//! follow from NetLogo's order of evaluation.

mod common;

use common::blank;

const CODE: &str = "globals [ n ]
to-report bump set n n + 1 report n end
to-report three report (list bump (bump * 10) bump) end
to-report none report (list) end
to-report one report (list bump) end
to-report many report (list bump bump bump bump bump bump bump bump bump bump) end
to-report fails report (list bump (1 / (n - n)) bump) end
to-report two report list bump bump end
to-report with-local let a bump report (list a bump a) end";

/// More rounds than the JIT's default number of runs before it compiles a body (32).
const ROUNDS: usize = 40;

fn yes(m: &mut logos_engine_native::Model, test: &str) -> bool {
    matches!(
        m.report(test),
        Ok(logos_engine_native::Value::Boolean(true))
    )
}

#[test]
fn list_works_its_inputs_out_in_order_each_once() {
    let mut m = blank(CODE);
    for round in 0..ROUNDS {
        m.run("set n 0").unwrap();
        assert!(yes(&mut m, "three = [1 20 3]"), "round {round}: three");
        assert!(yes(&mut m, "n = 3"), "round {round}: n after three");
        assert!(yes(&mut m, "none = []"), "round {round}: none");
        assert!(yes(&mut m, "one = [4]"), "round {round}: one");
        assert!(
            yes(&mut m, "many = [5 6 7 8 9 10 11 12 13 14]"),
            "round {round}: many"
        );
        let err = match m.report("fails") {
            Err(e) => e.to_string(),
            Ok(v) => panic!("round {round}: fails gave {v:?}"),
        };
        assert!(
            err.contains("Division by zero."),
            "round {round}: fails error {err}"
        );
        // The first input ran, the division failed, the third never ran.
        assert!(yes(&mut m, "n = 15"), "round {round}: n after fails");
        assert!(yes(&mut m, "two = [16 17]"), "round {round}: two");
        assert!(
            yes(&mut m, "with-local = [18 19 18]"),
            "round {round}: with-local"
        );
        assert!(yes(&mut m, "n = 19"), "round {round}: n after with-local");
        assert!(
            yes(&mut m, "[(list pxcor pycor bump)] of patch 0 0 = [0 0 20]"),
            "round {round}: in a patch's context"
        );
    }
}
