//! `fput`, `lput`, `patch x y` and `replace-item` work their inputs out in NetLogo's order,
//! each once, and give the same values and errors in every way the suite runs this file
//! (closures, the JIT at once, no JIT, the tree: `prims/lists.rs`, `prims/agents.rs`).

mod common;

use common::blank;

const CODE: &str = "globals [ n ]
to-report bump set n n + 1 report n end
to-report lput-order report lput bump (list bump) end
to-report fput-order report fput bump (list bump) end
to-report lput-bad let five 5 report lput bump five end
to-report patch-round report patch 1.4 -2.6 end
to-report patch-bad let s \"x\" report patch bump s end
to-report replace-in report replace-item 1 [1 2 3] bump end
to-report replace-frac report replace-item 1.7 [1 2 3] bump end
to-report replace-past report replace-item 3 [1 2 3] bump end
to-report replace-neg report replace-item -1 [1 2 3] bump end
to-report replace-not-list let five 5 report replace-item 1 five bump end
to-report replace-string report replace-item 1 \"abc\" \"x\" end
to-report replace-string-bad report replace-item 1 \"abc\" bump end
to-report local-lput let xs [] repeat 3 [ set xs lput bump xs ] report xs end";

/// More rounds than the JIT's default number of runs before it compiles a body (32).
const ROUNDS: usize = 40;

fn yes(m: &mut logos_engine_native::Model, test: &str) -> bool {
    matches!(
        m.report(test),
        Ok(logos_engine_native::Value::Boolean(true))
    )
}

fn error_of(m: &mut logos_engine_native::Model, reporter: &str) -> String {
    match m.report(reporter) {
        Err(e) => e.to_string(),
        Ok(v) => panic!("{reporter} gave {v:?}, expected an error"),
    }
}

#[test]
fn list_and_patch_reporters_keep_order_values_and_errors() {
    let mut m = blank(CODE);
    for round in 0..ROUNDS {
        let r = |what: &str| format!("round {round}: {what}");
        m.run("set n 0").unwrap();
        // The item first, then the list.
        assert!(yes(&mut m, "lput-order = [2 1]"), "{}", r("lput order"));
        assert!(yes(&mut m, "fput-order = [3 4]"), "{}", r("fput order"));
        // The item is worked out before the list is found not to be one.
        let e = error_of(&mut m, "lput-bad").to_lowercase();
        assert!(
            e.contains("expected input to be a list"),
            "{}: {e}",
            r("lput-bad")
        );
        assert!(yes(&mut m, "n = 5"), "{}", r("n after lput-bad"));
        // Coordinates rounded as NetLogo rounds them.
        assert!(
            yes(&mut m, "patch-round = patch 1 -3"),
            "{}",
            r("patch rounding")
        );
        // The test world is a torus (both axes wrap): 100 is column 1 of -16..16.
        assert!(
            yes(&mut m, "patch 100 0 = patch 1 0"),
            "{}",
            r("patch wraps")
        );
        // x is worked out before y is found not to be a number.
        let e = error_of(&mut m, "patch-bad").to_lowercase();
        assert!(
            e.contains("expected input to be a number"),
            "{}: {e}",
            r("patch-bad")
        );
        assert!(yes(&mut m, "n = 6"), "{}", r("n after patch-bad"));
        // replace-item: index, list, value, then the place is checked.
        assert!(yes(&mut m, "replace-in = [1 7 3]"), "{}", r("replace-in"));
        assert!(
            yes(&mut m, "replace-frac = [1 8 3]"),
            "{}",
            r("replace-frac")
        );
        let e = error_of(&mut m, "replace-past");
        assert!(
            e.contains("Can't find element 3"),
            "{}: {e}",
            r("replace-past")
        );
        assert!(yes(&mut m, "n = 9"), "{}", r("n after replace-past"));
        let e = error_of(&mut m, "replace-neg");
        assert!(
            e.contains("isn't greater than or equal to zero"),
            "{}: {e}",
            r("replace-neg")
        );
        assert!(yes(&mut m, "n = 10"), "{}", r("n after replace-neg"));
        // Not a list or string: NetLogo works the value out before it fails, and names the types
        // "a string or list" (recorded in `tests/data/speed_paths_netlogo.txt`, items 72-73).
        let e = error_of(&mut m, "replace-not-list");
        assert!(
            e.contains("REPLACE-ITEM expected input to be a string or list but got the number 5"),
            "{}: {e}",
            r("replace-not-list")
        );
        assert!(yes(&mut m, "n = 11"), "{}", r("n after replace-not-list"));
        assert!(
            yes(&mut m, "replace-string = \"axc\""),
            "{}",
            r("replace-string")
        );
        let e = error_of(&mut m, "replace-string-bad").to_lowercase();
        assert!(
            e.contains("expected input to be a string"),
            "{}: {e}",
            r("replace-string-bad")
        );
        assert!(yes(&mut m, "n = 12"), "{}", r("n after replace-string-bad"));
        // A local grown with lput in a loop.
        assert!(
            yes(&mut m, "local-lput = [13 14 15]"),
            "{}",
            r("local-lput")
        );
    }
}
