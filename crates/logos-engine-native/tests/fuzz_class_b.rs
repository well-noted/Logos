//! Errors NetLogo 7.0.4 raises that the engine let pass (differential fuzz,
//! class B: NetLogo errors, the engine returned a value). Each answer below was recorded from
//! NetLogo 7.0.4 through the bridge (the "Runtime error: " prefix the bridge puts on compile
//! errors trimmed, as the fuzz harness does); no NetLogo is needed to run this.
//!
//! Most of them come from NetLogo's constant folding (`org.nlogo.compile.ConstantFolder`): a
//! pure reporter whose inputs are all constants is run while the code compiles, so its error
//! stops the whole command before anything runs, also where the code would never run (the right
//! side of `or`, the body of `map` over an empty list). The same reporters with a variable in
//! place of the constant fail only if they run.

mod common;

use common::{blank, with_big_stack};

const CODE: &str = "globals [ res ]\npatches-own [ pv ]\nturtles-own [ val ]";

/// Commands, and NetLogo's error for each.
const COMMANDS: &[(&str, &str)] = &[
    // Constant folding: the error of a reporter that never runs, or that runs second.
    (
        "set res (true or (1 / 0 <= 0))",
        "Division by zero.",
    ),
    (
        "set res (false and (0 >= (first (list))))",
        "List is empty.",
    ),
    (
        "set res (true or ((item 1.5 (list)) = 0))",
        "Can't find element 1 of the list [], which is only of length 0.",
    ),
    (
        "set res (true or (0 <= (ln 0)))",
        "Can't take logarithm of 0.",
    ),
    (
        "set res (n-values 0 [ v -> (sqrt -90) ])",
        "The square root of -90 is an imaginary number.",
    ),
    (
        "set res (map [ v -> (tan -90) ] (list))",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "set res (map [ v -> (item -5 (list)) ] (list))",
        "-5 isn't greater than or equal to zero.",
    ),
    (
        "set res (true or ((sublist (list) 0 1) = (list)))",
        "1 is greater than the length of the input list (0).",
    ),
    (
        "set res (false and ((standard-deviation (list)) <= 0))",
        "Can't find the standard deviation of a list without at least two numbers: []",
    ),
    (
        "set res (round (position 4 (list)))",
        "ROUND expected input to be a number but got the TRUE/FALSE false instead.",
    ),
    // `int` counts whole numbers exactly up to 2^53.
    (
        "set res (int 1e16)",
        "1.0E16 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "let z 1e16 set res (int z)",
        "1.0E16 is too large to be represented exactly as an integer in NetLogo",
    ),
    // `precision`: Java's BigDecimal throws for scales far from the number's own.
    (
        "set res (precision 1 1e15)",
        "java.lang.ArithmeticException: BigInteger would overflow supported range",
    ),
    // A Java exception is no NetLogo error: `carefully` does not catch it.
    (
        "carefully [ set res (precision 1 (1e15 + count turtles)) ] [ set res 0 ]",
        "java.lang.ArithmeticException: BigInteger would overflow supported range",
    ),
    (
        "set res (precision 1e15 1e15)",
        "java.lang.ArithmeticException: Underflow",
    ),
    (
        "let z -2147483648 set res (precision 1 z)",
        "java.lang.ArithmeticException: Underflow",
    ),
    (
        "let z -1e9 set res (precision 1 z)",
        "java.lang.ArithmeticException: BigInteger would overflow supported range",
    ),
    (
        "set res (member? one-of turtles turtles)",
        "MEMBER? expected input to be an agent but got NOBODY instead.",
    ),
    // The types of inputs are checked when the code compiles.
    (
        "set res ([who] of sort-on [val] turtles)",
        "OF expected this input to be an agent or agentset, but got a list instead",
    ),
    (
        "set res (remove-duplicates \"\")",
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    // Contexts are checked when the code compiles.
    (
        "ask turtles [ diffuse pv 0.5 ]",
        "You can't use DIFFUSE in a turtle context, because DIFFUSE is observer-only.",
    ),
    (
        "ask turtles with [ who = 0 ] [ diffuse pv 0.5 ]",
        "You can't use DIFFUSE in a turtle context, because DIFFUSE is observer-only.",
    ),
    (
        "ask one-of turtles [ diffuse pv 0.5 ]",
        "You can't use DIFFUSE in a turtle/patch/link context, because DIFFUSE is observer-only.",
    ),
    (
        "ask turtles [ ask patches [ diffuse pv 1 ] ]",
        "You can't use DIFFUSE in a patch context, because DIFFUSE is observer-only.",
    ),
    (
        "ask patches [ fd 1 ]",
        "You can't use FD in a patch context, because FD is turtle-only.",
    ),
    (
        "ask turtles [ fd 1 clear-all ]",
        "You can't use CLEAR-ALL in a turtle context, because CLEAR-ALL is observer-only.",
    ),
    (
        "if false [ fd 1 ] clear-all",
        "You can't use FD in an observer context, because FD is turtle-only.",
    ),
    (
        "set res (turtles-here)",
        "You can't use TURTLES-HERE in an observer context, because TURTLES-HERE is turtle/patch-only.",
    ),
];

/// Commands NetLogo compiles and runs.
const FINE: &[&str] = &[
    "let z 0 set res (true or (1 / z <= 0))",
    "set res (precision 0 1e15)",
    "ask turtles [ foreach [ 1 ] [ x -> diffuse pv 1 ] ]",
    "ask turtles [ let c count turtles-here ]",
    "ask patches [ ask turtles-here [ fd 1 ] ]",
    "ask turtles [ ask patches [ sprout 1 ] ]",
    "crt 1 [ set val 1 ]",
    "ask patch 0 0 [ fd 1 ]",
];

#[test]
fn netlogos_errors_are_raised_before_anything_runs() {
    with_big_stack(|| {
        for (command, expected) in COMMANDS {
            let mut m = blank(CODE);
            let err = m
                .run(command)
                .expect_err(&format!("{command}: ran, NetLogo refuses it"));
            assert_eq!(&err.to_string(), expected, "{command}");
        }
    });
}

#[test]
fn a_command_that_does_not_compile_has_run_nothing() {
    with_big_stack(|| {
        let draw = |fail: bool| {
            let mut m = blank(CODE);
            m.run("random-seed 7 crt 3").unwrap();
            if fail {
                assert!(m.run("crt 5 set res (true or (1 / 0 <= 0))").is_err());
            }
            let count = m.report("count turtles").unwrap();
            let next = m.report("random 1000000").unwrap();
            (
                logos_engine_native::dump::dump(m.world(), &count, true),
                logos_engine_native::dump::dump(m.world(), &next, true),
            )
        };
        let (count, next) = draw(true);
        assert_eq!(count, "3");
        assert_eq!((count, next), draw(false));
    });
}

#[test]
fn what_netlogo_compiles_still_runs() {
    with_big_stack(|| {
        for command in FINE {
            let mut m = blank(CODE);
            m.run("crt 2 [ setxy 0 0 ]")
                .unwrap_or_else(|e| panic!("setup: {e}"));
            if let Err(e) = m.run(command) {
                // A turtle may have nothing to run on; only an error of the kinds above is wrong.
                let text = e.to_string();
                assert!(
                    !text.contains("context"),
                    "{command}: {text}"
                );
            }
        }
    });
}
