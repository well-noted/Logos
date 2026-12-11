//! `mean`, `sum`, `max`, `min`, `median`, `variance`, `standard-deviation` and `length` of a
//! `sublist`, `but-first` or `but-last` read the part of the list where it is, by index, with no
//! list made (`prims/math.rs` `statistic_range`, `prims/lists.rs` `sublist_range`, the closures
//! in `closure.rs`). Each gives what the same reduction of the part made first gives (the
//! `sublist` put in a `let` and reduced), values and error messages alike, whichever way the
//! engine runs the code (tree, closures, machine code: the suite runs this file under each),
//! and a draw after it shows no draw was added or left out.
//!
//! NetLogo's own answers for the same cases are recorded in
//! `crates/logos-native-bridge/tests/list_ranges.rs`.

mod common;

use common::blank;

const REDUCTIONS: &[&str] = &[
    "mean",
    "sum",
    "max",
    "min",
    "median",
    "variance",
    "standard-deviation",
    "length",
];

fn code() -> String {
    let mut c = String::from(
        "globals [ xs seen yes ]
to-report bump [ x ] set seen lput x seen report x end
to-report from-xs set seen lput 0 seen report xs end
",
    );
    for (i, r) in REDUCTIONS.iter().enumerate() {
        c.push_str(&format!(
            "to-report own-{i} [ a b ] report {r} sublist xs a b end
to-report gen-{i} [ a b ] let s sublist xs a b report {r} (ifelse-value yes [ s ] [ 0 ]) end
to-report own-first-{i} report {r} but-first xs end
to-report gen-first-{i} let s but-first xs report {r} (ifelse-value yes [ s ] [ 0 ]) end
to-report own-last-{i} report {r} but-last xs end
to-report gen-last-{i} let s but-last xs report {r} (ifelse-value yes [ s ] [ 0 ]) end
to-report own-whole-{i} report {r} xs end
to-report gen-whole-{i} report {r} (ifelse-value yes [ xs ] [ 0 ]) end
to-report own-order-{i} [ a b ] set seen [] let k {r} sublist (from-xs) (bump a) (bump b) report (list k seen) end
to-report gen-order-{i} [ a b ] set seen [] let s sublist (from-xs) (bump a) (bump b) let k {r} (ifelse-value yes [ s ] [ 0 ]) report (list k seen) end
"
        ));
    }
    c
}

fn shown(r: Result<logos_engine_native::Value, impl std::fmt::Display>) -> String {
    match r {
        Ok(v) => format!("{v:?}"),
        Err(e) => format!("error: {e}"),
    }
}

/// The lists, long enough to be one array and (after a `lput`) a tree.
fn lists() -> Vec<String> {
    let mut all: Vec<String> = [
        "[ 1 2 3 4 5 6 7 8 9 10 ]",
        "[ 0.1 0.2 0.3 1e16 -1e16 0.7 0.1 0.2 0.3 0.4 ]",
        "[ 1 \"a\" 2 true 3 [ 4 ] 5 6 7 8 ]",
        "[ \"a\" \"b\" true \"c\" \"d\" \"e\" \"f\" \"g\" \"h\" \"i\" ]",
        "[ 1e308 1e308 1e308 1e308 1e308 1e308 1e308 1e308 1e308 1e308 ]",
        "[ 3 ]",
        "[ ]",
        "5",
        "\"abcdefghij\"",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    // A tree: longer than an array stays, and changed once.
    all.push("lput 0.5 fput 0.25 n-values 300 [ i -> (i * 0.37) mod 7.1 + 1e-7 ]".to_owned());
    all.push("lput 1e16 fput 0.1 n-values 300 [ i -> 1 / (i + 1) + (i mod 7) * 1e-9 ]".to_owned());
    all.push("n-values 300 [ i -> 1 / (i + 1) ]".to_owned());
    all
}

const RANGES: &[(&str, &str)] = &[
    ("0", "10"),
    ("2", "5"),
    ("3", "3"),
    ("0", "0"),
    ("10", "10"),
    ("5", "2"),
    ("-1", "3"),
    ("-1", "-2"),
    ("2", "11"),
    ("11", "12"),
    ("2.7", "5.9"),
    ("1.5", "1.5"),
    ("2.5", "2.1"),
    ("-0.5", "2"),
    ("-1.5", "2"),
    ("0", "1e10"),
    ("1e10", "2"),
    ("1", "100"),
    ("100", "200"),
    ("0", "302"),
    ("250", "302"),
    ("301", "302"),
    ("7", "90"),
    ("0", "40"),
    ("\"a\"", "3"),
    ("1", "\"b\""),
    ("\"a\"", "\"b\""),
    ("true", "3"),
    ("1", "(1 / 0)"),
    ("(1 / 0)", "2"),
    ("\"a\"", "(1 / 0)"),
    ("-1", "\"b\""),
];

#[test]
fn ranges_read_in_place_give_what_the_part_made_first_gives() {
    let mut m = blank(&code());
    let mut wrong = Vec::new();
    let mut compared = 0;
    for xs in lists() {
        m.run(&format!("set yes true set xs {xs}")).unwrap();
        for (i, r) in REDUCTIONS.iter().enumerate() {
            let mut each = |own: String, gen_: String, what: &str| {
                // Several times, so code compiled after warming up is compared too.
                for round in 0..4 {
                    m.run("random-seed 7").unwrap();
                    let a = shown(m.report(&own));
                    let a_draw = shown(m.report("random 1000000"));
                    m.run("random-seed 7").unwrap();
                    let b = shown(m.report(&gen_));
                    let b_draw = shown(m.report("random 1000000"));
                    compared += 1;
                    if (&a, &a_draw) != (&b, &b_draw) {
                        wrong.push(format!(
                            "{r} {what} xs={xs} round {round}: {a} (then {a_draw}) where the part made first gives {b} (then {b_draw})"
                        ));
                    }
                }
            };
            each(
                format!("own-whole-{i}"),
                format!("gen-whole-{i}"),
                "whole",
            );
            each(
                format!("own-first-{i}"),
                format!("gen-first-{i}"),
                "but-first",
            );
            each(format!("own-last-{i}"), format!("gen-last-{i}"), "but-last");
            for (a, b) in RANGES {
                each(
                    format!("own-{i} ({a}) ({b})"),
                    format!("gen-{i} ({a}) ({b})"),
                    &format!("{a} {b}"),
                );
                each(
                    format!("own-order-{i} ({a}) ({b})"),
                    format!("gen-order-{i} ({a}) ({b})"),
                    &format!("in order {a} {b}"),
                );
            }
        }
    }
    assert!(compared > 5000);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The sums are added in the list's order, to the last digit: a list whose sum depends on it.
#[test]
fn sums_are_taken_in_list_order() {
    let mut m = blank(&code());
    m.run("set yes true set xs [ 1e16 1 1 1 1 1 1 1 1 1 -1e16 0.5 ]").unwrap();
    for _ in 0..4 {
        let part = shown(m.report("own-1 0 12"));
        let whole = shown(m.report("sum xs"));
        let by_hand = shown(m.report(
            "reduce [ [s x] -> s + x ] fput 0 xs",
        ));
        assert_eq!(part, whole);
        assert_eq!(part, by_hand);
        let part = shown(m.report("own-1 0 11"));
        assert_eq!(part, shown(m.report("reduce [ [s x] -> s + x ] fput 0 sublist xs 0 11")));
    }
}
