//! `map` with an anonymous reporter that reads only its own inputs reads a `but-first`,
//! `but-last` or `sublist` input in place, `sum` of such a `map` adds as it goes, and `item`
//! takes an item of a list read in place (`closure.rs`). Each gives what the general path
//! gives: the same reporter made to read a local of the procedure (`ifelse-value k = 0 [ ... ]`, `k` being 0) goes
//! the way `prims/lists.rs` goes, and the two must agree, values and error messages alike.

mod common;

use common::blank;

const CODE: &str = "globals [ xs ys ]
to-report own-sum report sum (map [ [a b] -> a * b ] (but-first xs) (sublist ys 1 3)) end
to-report gen-sum let k 0 report sum (map [ [a b] -> ifelse-value k = 0 [ a * b ] [ 0 ] ] (but-first xs) (sublist ys 1 3)) end
to-report own-map report (map [ [a b] -> a - b ] (but-last xs) (but-first ys)) end
to-report gen-map let k 0 report (map [ [a b] -> ifelse-value k = 0 [ a - b ] [ 0 ] ] (but-last xs) (but-first ys)) end
to-report own-one report sum (map [ a -> a ] sublist xs 0 2) end
to-report gen-one let k 0 report sum (map [ a -> ifelse-value k = 0 [ a ] [ 0 ] ] sublist xs 0 2) end
to-report own-few report map [ [a b] -> a ] xs end
to-report gen-few let k 0 report map [ [a b] -> ifelse-value k = 0 [ a ] [ 0 ] ] xs end
to-report own-item report item 1 xs end
to-report gen-item report item 1 the-xs end
to-report the-xs report xs end";

fn shown(r: Result<logos_engine_native::Value, impl std::fmt::Display>) -> String {
    match r {
        Ok(v) => format!("{v:?}"),
        Err(e) => format!("error: {e}"),
    }
}

#[test]
fn parts_read_in_place_give_what_the_general_path_gives() {
    let cases: &[(&str, &str)] = &[
        ("[1 2 3]", "[4 5 6 7]"),
        ("[1.5 2.25 3]", "[0.1 0.2 0.3 0.4]"),
        ("[]", "[4 5 6 7]"),
        ("[1 2 3]", "[4 5]"),
        ("[1 2 3]", "[]"),
        ("\"abc\"", "[4 5 6 7]"),
        ("[1 2 3]", "\"abcd\""),
        ("[1 2 3 4]", "[4 5 6 7]"),
        ("[1 \"x\" true]", "[4 5 6 7]"),
        ("[1 2 3]", "[\"a\" 5 \"b\" 7]"),
        ("[1e308 1e308 1e308]", "[1e308 1e308 1e308 1]"),
        ("[3]", "[4 5]"),
        ("17", "[4 5 6 7]"),
    ];
    let mut m = blank(CODE);
    let mut wrong = Vec::new();
    let mut compared = 0;
    for (xs, ys) in cases {
        m.run(&format!("set xs {xs} set ys {ys}")).unwrap();
        for name in ["sum", "map", "one", "few", "item"] {
            // Several times, so code compiled after warming up is compared too.
            for round in 0..4 {
                let own = shown(m.report(&format!("own-{name}")));
                let general = shown(m.report(&format!("gen-{name}")));
                compared += 1;
                if own != general {
                    wrong.push(format!(
                        "{name} xs={xs} ys={ys} round {round}: {own} where the general path gives {general}"
                    ));
                }
            }
        }
    }
    assert!(compared > 200);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `item` of a string: ASCII strings take the closures' shortcut, others the primitive; both
/// give NetLogo's characters and errors, on every engine the suite runs. The texts for index
/// -1 and for an empty string, and `item -0.5` giving the first character, are NetLogo 7.0.4's
/// (recorded: `tests/speed_paths_netlogo.rs`, items 51 to 53).
#[test]
fn items_of_strings() {
    let mut m = blank(
        "globals [ s ]
to-report it [ i ] report item i s end
to-report it-made [ i ] report item i (word s) end",
    );
    let cases: &[(&str, &str, &str)] = &[
        ("\"abc\"", "0", "\"a\""),
        ("\"abc\"", "2", "\"c\""),
        ("\"abc\"", "2.9", "\"c\""),
        ("\"abc\"", "-0.5", "\"a\""),
        (
            "\"abc\"",
            "3",
            "error: Can't find element 3 of the list abc, which is only of length 3.",
        ),
        (
            "\"abc\"",
            "-1",
            "error: -1 isn't greater than or equal to zero.",
        ),
        (
            "\"\"",
            "0",
            "error: Can't find element 0 of the list , which is only of length 0.",
        ),
        ("\"a\u{e9}\u{2603}\"", "1", "\"\u{e9}\""),
        ("\"a\u{e9}\u{2603}\"", "2", "\"\u{2603}\""),
    ];
    let mut wrong = Vec::new();
    for (s, i, want) in cases {
        m.run(&format!("set s {s}")).unwrap();
        for name in ["it", "it-made"] {
            for _ in 0..4 {
                let got = shown(m.report(&format!("{name} {i}")));
                let got = match got
                    .strip_prefix("String(")
                    .and_then(|g| g.strip_suffix(')'))
                {
                    Some(inner) => inner.to_owned(),
                    None => got,
                };
                if got != *want {
                    wrong.push(format!("{name} {i} of {s}: {got}, not {want}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `reduce sentence` (and `se`, and the reporter written out) joins the items in one list
/// (`closure.rs`); a reporter that reads a local of the procedure goes the way
/// `prims/lists.rs` goes, and both agree, values and errors alike. NetLogo's own values for two
/// such inputs are recorded in `tests/speed_paths_netlogo.rs` (items 54 and 55).
#[test]
fn reduce_sentence_gives_what_the_fold_gives() {
    let mut m = blank(
        "globals [ xs ]
to-report short report reduce sentence xs end
to-report short-se report reduce se xs end
to-report written report reduce [ [a b] -> sentence a b ] xs end
to-report general let k 0 report reduce [ [a b] -> ifelse-value k = 0 [ sentence a b ] [ 0 ] ] xs end
to-report swapped report reduce [ [a b] -> sentence b a ] xs end
to-report general-swapped let k 0 report reduce [ [a b] -> ifelse-value k = 0 [ sentence b a ] [ 0 ] ] xs end",
    );
    let cases = [
        "[]",
        "[1]",
        "[[1 2]]",
        "[[1] [2 3]]",
        "[1 2]",
        "[[1] 2 [3 [4]]]",
        "[\"a\" [\"b\"] [] true]",
        "[[] []]",
        "[[[1 2]] [[3]]]",
        "[0 [1 2] 3 [4 5 6] [] 7]",
        "\"abc\"",
        "17",
    ];
    let mut wrong = Vec::new();
    for xs in cases {
        m.run(&format!("set xs {xs}")).unwrap();
        for _ in 0..4 {
            let general = shown(m.report("general"));
            for name in ["short", "short-se", "written"] {
                let got = shown(m.report(name));
                if got != general {
                    wrong.push(format!("{name} of {xs}: {got}, not {general}"));
                }
            }
            let (got, want) = (
                shown(m.report("swapped")),
                shown(m.report("general-swapped")),
            );
            if got != want {
                wrong.push(format!("swapped of {xs}: {got}, not {want}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `[ v ] of` one agent reads the variable straight from a patch or a living turtle
/// (`closure.rs`); the same with a reporter that reads a local goes the general way, and both
/// agree: patch and turtle variables of patches and turtles, and a dead turtle. NetLogo's errors
/// for nobody and for a dead turtle are recorded in `tests/speed_paths_netlogo.rs` (items 56 and 63).
#[test]
fn a_variable_of_one_agent_is_what_the_general_path_gives() {
    let mut m = blank(
        "globals [ ghost ] turtles-own [ energy ] patches-own [ food ]
to setup
  clear-all
  ask patches [ set food pxcor * 10 + pycor set pcolor pxcor ]
  crt 3 [ setxy who who set energy who * 2 set color 5 + who ]
  set ghost turtle 0
end
to-report one [ a ] report [ food ] of a end
to-report one-pc [ a ] report [ pcolor ] of a end
to-report one-energy [ a ] report [ energy ] of a end
to-report one-color [ a ] report [ color ] of a end
to-report gen [ a ] let k 0 report [ ifelse-value k = 0 [ food ] [ 0 ] ] of a end
to-report gen-pc [ a ] let k 0 report [ ifelse-value k = 0 [ pcolor ] [ 0 ] ] of a end
to-report gen-energy [ a ] let k 0 report [ ifelse-value k = 0 [ energy ] [ 0 ] ] of a end
to-report gen-color [ a ] let k 0 report [ ifelse-value k = 0 [ color ] [ 0 ] ] of a end",
    );
    m.run("setup").unwrap();
    let mut wrong = Vec::new();
    for _ in 0..2 {
        for agent in ["patch 1 2", "patch -3 0", "turtle 1", "turtle 2", "ghost"] {
            for (own, general) in [
                ("one", "gen"),
                ("one-pc", "gen-pc"),
                ("one-energy", "gen-energy"),
                ("one-color", "gen-color"),
            ] {
                for _ in 0..4 {
                    // An agent that can't run the code is refused in different words by a
                    // variable alone (`[ energy ] of a`) and by a block that holds it, as NetLogo
                    // has it (`tests/agent_kinds_refused.rs`): only that it is refused is compared.
                    let words = |s: String| {
                        if s.starts_with("error") {
                            "error".to_owned()
                        } else {
                            s
                        }
                    };
                    let got = words(shown(m.report(&format!("{own} {agent}"))));
                    let want = words(shown(m.report(&format!("{general} {agent}"))));
                    if got != want {
                        wrong.push(format!("{own} {agent}: {got}, not {want}"));
                    }
                }
            }
        }
        m.run("ask turtles with [ who = 0 ] [ die ]").unwrap();
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
