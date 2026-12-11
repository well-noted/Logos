//! Differential fuzz: which error of code that does not compile comes first, and
//! its words (a type error in code a program runs is the compile-time kind).
//! Every answer is NetLogo 7.0.4's, recorded by running the program through its bridge (an
//! error is the message, with the bridge's "Runtime error: " put on compile errors trimmed; inside
//! `carefully`, the `error-message`, or "no error"), so no NetLogo is needed here. The code runs
//! from the observer.

mod common;

use common::blank;
use logos_engine_native::Model;

const CODE: &str = r#"globals [ res ]
turtles-own [ val ]
patches-own [ pv ]
to setup
  crt 2 [ setxy 1 1 ]
end"#;

/// The error of a program that doesn't compile (or fails the first time it runs).
fn typed(m: &mut Model, code: &str) -> Result<(), String> {
    m.run(code).map(|_| ()).map_err(|e| {
        let text = e.to_string();
        // A syntax error says where it is: " (at 58..61)".
        match text.rsplit_once(" (at ") {
            Some((message, place)) if place.ends_with(')') => message.to_owned(),
            _ => text,
        }
    })
}

fn all_errors(m: &mut Model, table: &[(&str, &str)]) {
    let mut wrong = Vec::new();
    for (code, expected) in table {
        match typed(m, code) {
            Err(got) if got == *expected => {}
            other => wrong.push(format!(
                "{code}\n    NetLogo: {expected}\n    here:    {other:?}"
            )),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// NetLogo's parser reads left to right, an anonymous procedure's body after the other inputs of the
/// primitive it is an input of, checks a primitive's input types once it has them all, and checks
/// contexts last.
const ORDER: &[(&str, &str)] = &[
    (
        "set res (remove-duplicates \"abca\")",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (remove-duplicates \"\")",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (remove-duplicates 5)",
        "REMOVE-DUPLICATES expected this input to be a list, but got a number instead",
    ),
    (
        "set res (remove-duplicates true)",
        "REMOVE-DUPLICATES expected this input to be a list, but got a TRUE/FALSE instead",
    ),
    (
        "set res (read-from-string (remove-duplicates \"Zebra\"))",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res ((remove-duplicates \"\") < \"\")",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (substring (remove-duplicates \"\") 0 0)",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (remove-duplicates \"\" = 1)",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (sort \"abc\")",
        "SORT expected this input to be a list or agentset, but got a string instead",
    ),
    (
        "set res (sort-by < \"abc\")",
        "SORT-BY expected this input to be a list or agentset, but got a string instead",
    ),
    (
        "set res (shuffle \"abc\")",
        "SHUFFLE expected this input to be a list, but got a string instead",
    ),
    (
        "set res (sublist \"abc\" 0 1)",
        "SUBLIST expected this input to be a list, but got a string instead",
    ),
    (
        "set res (n-of 1 \"abc\")",
        "N-OF expected this input to be a list or agentset, but got a string instead",
    ),
    (
        "set res (one-of \"abc\")",
        "ONE-OF expected this input to be a list or agentset, but got a string instead",
    ),
    (
        "set res (map [ x -> x ] \"abc\")",
        "MAP expected this input to be a list, but got a string instead",
    ),
    (
        "set res (reduce + \"abc\")",
        "REDUCE expected this input to be a list, but got a string instead",
    ),
    (
        "set res (filter [ x -> true ] \"abc\")",
        "FILTER expected this input to be a list, but got a string instead",
    ),
    (
        "set res (max \"abc\")",
        "MAX expected this input to be a list, but got a string instead",
    ),
    (
        "set res (sum \"abc\")",
        "SUM expected this input to be a list, but got a string instead",
    ),
    (
        "set res (fput 1 \"abc\")",
        "FPUT expected this input to be a list, but got a string instead",
    ),
    (
        "set res (lput 1 \"abc\")",
        "LPUT expected this input to be a list, but got a string instead",
    ),
    (
        "set res (is-list? (remove-duplicates \"a\"))",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (\"a\" + distancexy 0 0)",
        "+ expected this input to be a number, but got a string instead",
    ),
    (
        "set res (read-from-string (distancexy 0 0))",
        "READ-FROM-STRING expected this input to be a string, but got a number instead",
    ),
    (
        "set res (distancexy 0 (read-from-string 5))",
        "READ-FROM-STRING expected this input to be a string, but got a number instead",
    ),
    (
        "set res (distancexy 0 \"a\")",
        "DISTANCEXY expected this input to be a number, but got a string instead",
    ),
    (
        "set res (remove-duplicates (read-from-string 5))",
        "READ-FROM-STRING expected this input to be a string, but got a number instead",
    ),
    (
        "set res (read-from-string (remove-duplicates \"a\"))",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (read-from-string (read-from-string 5))",
        "READ-FROM-STRING expected this input to be a string, but got a number instead",
    ),
    (
        "set res (read-from-string (remove-duplicates (read-from-string 5)))",
        "READ-FROM-STRING expected this input to be a string, but got a number instead",
    ),
    (
        "set res (remove-duplicates (remove-duplicates \"a\"))",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (abs (remove-duplicates \"a\"))",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (count turtles-here + remove-duplicates \"a\")",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (remove-duplicates \"a\") + (read-from-string 5)",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (read-from-string 5) + (remove-duplicates \"a\")",
        "READ-FROM-STRING expected this input to be a string, but got a number instead",
    ),
    (
        "set res (list (read-from-string 5) (remove-duplicates \"a\"))",
        "READ-FROM-STRING expected this input to be a string, but got a number instead",
    ),
    (
        "set res (list (remove-duplicates \"a\") (read-from-string 5))",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (list (remove-duplicates \"a\") (distancexy 0 0))",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (list (distancexy 0 0) (remove-duplicates \"a\"))",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (list (remove-duplicates \"a\") foo)",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (list foo (remove-duplicates \"a\"))",
        "Nothing named FOO has been defined.",
    ),
    (
        "set res (list (distancexy 0 0) foo)",
        "Nothing named FOO has been defined.",
    ),
    (
        "set res (list foo (distancexy 0 0))",
        "Nothing named FOO has been defined.",
    ),
    (
        "set res (list (remove-duplicates \"a\") (map [ x -> y ] (list 1)))",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (list (map [ x -> y ] (list 1)) (remove-duplicates \"a\"))",
        "Nothing named Y has been defined.",
    ),
    (
        "foreach (map [ q_ -> q_ * v1 ] (n-values 20 [ 0 -> v1 ])) [ v1 -> set res 0 ]",
        "Expected a variable name here",
    ),
    (
        "foreach (list 1) [ v1 -> set res 0 ] set res (remove-duplicates \"a\")",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (remove-duplicates \"a\") foreach (list 1) [ v1 -> set res v2 ]",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (remove-duplicates \"a\") foreach (list 1) [ v1 -> let v1 2 ]",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "foreach (list 1) [ v1 -> let v1 2 ] set res (remove-duplicates \"a\")",
        "There is already a local variable here called V1",
    ),
    (
        "foreach (list 1) [ v1 -> let v1 2 ] set res (distancexy 0 0)",
        "There is already a local variable here called V1",
    ),
    (
        "set res (distancexy 0 0) foreach (list 1) [ v1 -> let v1 2 ]",
        "There is already a local variable here called V1",
    ),
    (
        "set res (distancexy 0 0) set res foo",
        "Nothing named FOO has been defined.",
    ),
    (
        "set res foo set res (distancexy 0 0)",
        "Nothing named FOO has been defined.",
    ),
    (
        "set res (distancexy 0 0) set res (1 / 0)",
        "You can't use DISTANCEXY in an observer context, because DISTANCEXY is turtle/patch-only.",
    ),
    (
        "set res (1 / 0) set res (distancexy 0 0)",
        "You can't use DISTANCEXY in an observer context, because DISTANCEXY is turtle/patch-only.",
    ),
    (
        "set res (1 / 0) set res (remove-duplicates \"a\")",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (remove-duplicates \"a\") set res (1 / 0)",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (abs [1 2])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res ([1 2] + 1)",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (1 + [1 2])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (sqrt [1])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res ([1] < 2)",
        "Expected an agent or number or string here, rather than a list or block.",
    ),
    (
        "set res (2 < [1])",
        "Expected an agent or number or string here, rather than a list or block.",
    ),
    (
        "set res (item [1] [2])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (read-from-string [1])",
        "Expected a string here, rather than a list or block.",
    ),
    (
        "set res (distancexy [1] 2)",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "ask turtle 0 [ fd [1] ]",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (turtle [1])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (not [1])",
        "Expected a TRUE/FALSE here, rather than a list or block.",
    ),
    (
        "set res ([1] and true)",
        "Expected a TRUE/FALSE here, rather than a list or block.",
    ),
    (
        "set res (count [1])",
        "Expected an agentset here, rather than a list or block.",
    ),
    (
        "set res ([1] ^ 2)",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (ln [1])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (round [1])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (random [1])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (random-float [1])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (precision [1] 2)",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (precision 2 [1])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (sublist [1] 0 [1])",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (substring \"abc\" [1] 2)",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (patch [1] 2)",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (ifelse-value [1] [ 1 ] [ 2 ])",
        "Expected a TRUE/FALSE here, rather than a list or block.",
    ),
    (
        "if [1] [ set res 1 ]",
        "Expected a TRUE/FALSE here, rather than a list or block.",
    ),
    (
        "set res (false + 1)",
        "+ expected this input to be a number, but got a TRUE/FALSE instead",
    ),
    (
        "set res (runresult \"false + 1\")",
        "+ expected this input to be a number, but got a TRUE/FALSE instead",
    ),
    (
        "set res (runresult \"(false + 1)\")",
        "+ expected this input to be a number, but got a TRUE/FALSE instead",
    ),
    (
        "set res (runresult (word \"(\" (position 0 (list)) \" + 1)\"))",
        "+ expected this input to be a number, but got a TRUE/FALSE instead",
    ),
    (
        "set res (runresult (word \"(\" (position 0 (list)) \" * 2)\"))",
        "* expected this input to be a number, but got a TRUE/FALSE instead",
    ),
    (
        "set res (runresult \"(1 + true)\")",
        "+ expected this input to be a number, but got a TRUE/FALSE instead",
    ),
    (
        "set res (runresult \"(\\\"a\\\" + 1)\")",
        "+ expected this input to be a number, but got a string instead",
    ),
    (
        "set res (runresult \"(abs \\\"a\\\")\")",
        "ABS expected this input to be a number, but got a string instead",
    ),
    (
        "set res (runresult \"(sqrt true)\")",
        "SQRT expected this input to be a number, but got a TRUE/FALSE instead",
    ),
    (
        "set res (runresult \"(list 1 + 2 \\\"a\\\" - 1)\")",
        "To use a non-default number of inputs, you need to put parentheses around this.",
    ),
    (
        "set res (runresult \"(remove-duplicates \\\"a\\\")\")",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        "set res (runresult \"(read-from-string 5)\")",
        "READ-FROM-STRING expected this input to be a string, but got a number instead",
    ),
    (
        "set res (runresult (word \"(\" (read-from-string \"[1 2]\") \" + 1)\"))",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (runresult (word \"(\" (read-from-string \"true\") \" + 1)\"))",
        "+ expected this input to be a number, but got a TRUE/FALSE instead",
    ),
    (
        "set res (runresult \"( [1 2] + 1)\")",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (runresult \"([1 2] + 1)\")",
        "Expected a number here, rather than a list or block.",
    ),
    (
        "set res (runresult \"(a + 1)\")",
        "Nothing named A has been defined.",
    ),
    (
        "set res (runresult \"(false + 1) + (read-from-string 5)\")",
        "+ expected this input to be a number, but got a TRUE/FALSE instead",
    ),
    (
        "run \"set res (false + 1)\"",
        "+ expected this input to be a number, but got a TRUE/FALSE instead",
    ),
];

#[test]
fn compile_errors_come_in_netlogos_order_and_words() {
    let mut m = blank(CODE);
    m.run("setup").unwrap();
    all_errors(&mut m, ORDER);
}
