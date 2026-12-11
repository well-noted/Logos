//! Differential fuzz: an anonymous procedure is refused for an agent it isn't for.
//! Every answer is NetLogo 7.0.4's, recorded by running the program through its bridge (an
//! error is the message, with the bridge's "Runtime error: " put on compile errors trimmed; inside
//! `carefully`, the `error-message`, or "no error"), so no NetLogo is needed here. The code runs
//! from the observer.

mod common;

use common::blank;
use logos_engine_native::{Model, Value};

const CODE: &str = r#"globals [ res ]
turtles-own [ val ]
patches-own [ pv ]
to setup
  crt 2 [ setxy 1 1 ]
end"#;

/// Each program typed to the observer inside `carefully`, as the recordings were made.
fn caught(m: &mut Model, code: &str) -> String {
    m.run(&format!(
        "let m \"no error\" carefully [ {code} ] [ set m error-message ] set res m"
    ))
    .unwrap_or_else(|e| panic!("{code}: {e}"));
    let Value::String(got) = m.report("res").unwrap() else {
        panic!("{code}: res is not a string")
    };
    got.to_string()
}

/// An anonymous procedure is refused for an agent it isn't for when it is run, before anything in it
/// runs, and the first primitive or variable in it that not everyone can use says who it is for.
const WRONG_AGENT: &[(&str, &str)] = &[
    (
        "foreach (list 1) [ x -> fd 1 ]",
        "this code can't be run by the observer, only by a turtle",
    ),
    (
        "foreach (list 1) [ x -> set res distancexy 0 0 ]",
        "this code can't be run by the observer",
    ),
    (
        "foreach (list 1) [ x -> set res count turtles in-radius 2 ]",
        "this code can't be run by the observer",
    ),
    (
        "foreach (list 1) [ x -> set res count turtles-here ]",
        "this code can't be run by the observer",
    ),
    (
        "set res (n-values 3 [ i -> distancexy i 8 ])",
        "this code can't be run by the observer",
    ),
    (
        "set res (map [ q -> q * count turtles in-radius 3 ] (list 1 2))",
        "this code can't be run by the observer",
    ),
    (
        "foreach (list 1) [ x -> set pcolor 1 fd 1 ]",
        "this code can't be run by the observer",
    ),
    (
        "foreach (list 1) [ x -> fd 1 set pcolor 1 ]",
        "this code can't be run by the observer, only by a turtle",
    ),
    (
        "foreach (list 1) [ x -> set res val ]",
        "this code can't be run by the observer, only by a turtle",
    ),
    (
        "foreach (list 1) [ x -> set res pv ]",
        "this code can't be run by the observer",
    ),
    (
        "foreach (list 1) [ x -> set res end1 ]",
        "this code can't be run by the observer, only by a link",
    ),
    (
        "foreach (list 1) [ x -> sprout 1 ]",
        "this code can't be run by the observer, only by a patch",
    ),
    ("foreach (list) [ x -> set res distancexy 0 0 ]", "no error"),
    (
        "ask turtle 0 [ foreach (list 1) [ x -> set res distancexy 0 0 ] ]",
        "no error",
    ),
    (
        "ask patch 0 0 [ foreach (list 1) [ x -> fd 1 ] ]",
        "this code can't be run by a patch, only by a turtle",
    ),
    (
        "ask patch 0 0 [ foreach (list 1) [ x -> set res distancexy 0 0 ] ]",
        "no error",
    ),
    (
        "foreach (list 1) [ x -> ask turtles [ set res xcor ] ]",
        "no error",
    ),
    (
        "foreach (list 1) [ x -> if true [ set res xcor ] ]",
        "this code can't be run by the observer, only by a turtle",
    ),
    (
        "run [ -> fd 1 ]",
        "this code can't be run by the observer, only by a turtle",
    ),
    (
        "set res (runresult [ -> xcor ])",
        "this code can't be run by the observer, only by a turtle",
    ),
    (
        "set res (filter [ x -> distancexy 0 0 > x ] (list 1 2))",
        "this code can't be run by the observer",
    ),
    (
        "set res (reduce [ [a b] -> a + b + distancexy 0 0 ] (list 1 2))",
        "this code can't be run by the observer",
    ),
    (
        "set res (sort-by [ [a b] -> distancexy 0 0 < a ] (list 1 2))",
        "this code can't be run by the observer",
    ),
    (
        "foreach (list 1) [ x -> set res 5 set res xcor ]",
        "this code can't be run by the observer, only by a turtle",
    ),
];

#[test]
fn an_anonymous_procedure_is_refused_for_the_wrong_agent_as_netlogo_does() {
    let mut m = blank(CODE);
    m.run("setup").unwrap();
    for (code, expected) in WRONG_AGENT {
        assert_eq!(caught(&mut m, code), *expected, "{code}");
    }
}
