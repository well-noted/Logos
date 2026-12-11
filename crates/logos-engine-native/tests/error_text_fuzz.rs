//! The text of errors the differential fuzz found worded differently from
//! NetLogo 7.0.4. Each pair is NetLogo's recorded answer,
//! so no NetLogo is needed here. The code runs from the observer through `run`/`runresult`.

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ out ]
to setup
  crt 2 [ setxy 1 1 ]
end
to-report try-reporter [ s ]
  let r ""
  carefully [ set r runresult s ] [ set r error-message ]
  report r
end
to-report try-command [ s ]
  let r "no error"
  carefully [ run s ] [ set r error-message ]
  report r
end"#;

const REPORTERS: &[(&str, &str)] = &[
    (
        "reduce + (list)",
        "The list argument to reduce must not be empty.",
    ),
    (
        "n-values -1 [ v1 -> 7 ]",
        "N-VALUES cannot take a negative number.",
    ),
    ("asin 2", "math operation produced a non-number"),
    ("acos -7", "math operation produced a non-number"),
    ("asin 1e16", "math operation produced a non-number"),
    ("log -1 0", "Can't take logarithm of -1."),
    ("log 0 0", "Can't take logarithm of 0."),
    ("log 7 -7", "-7 isn't a valid base for a logarithm."),
    ("log 2 0", "0 isn't a valid base for a logarithm."),
    (
        "log -93898.79902741268 5",
        "Can't take logarithm of -93,898.799.",
    ),
    (
        "ln -1332514451.031284",
        "Can't take logarithm of -1,332,514,451.031.",
    ),
    (
        "sqrt -0.7963302831518024",
        "The square root of -0.796 is an imaginary number.",
    ),
    (
        "sqrt -2147483648",
        "The square root of -2,147,483,648 is an imaginary number.",
    ),
    (
        "mean (list)",
        "Can't find the mean of a list with no numbers: [].",
    ),
    (
        "median (list)",
        "Can't find the median of a list with no numbers: [].",
    ),
    (
        "variance (list 2)",
        "Can't find the variance of a list without at least two numbers: [2].",
    ),
    (
        "min (list)",
        "Can't find the minimum of a list with no numbers: []",
    ),
    ("sublist (list) 2 1", "1 is less than 2."),
    ("sublist (list) 1e15 17", "17 is less than 2,147,483,647."),
    (
        "sublist (list) 0 8",
        "8 is greater than the length of the input list (0).",
    ),
    (
        "n-of 2 (list)",
        "Requested 2 random items from a list of length 0.",
    ),
    (
        "n-of 1 (list)",
        "Requested 1 random items from a list of length 0.",
    ),
    (
        "[who] of n-of 3 turtles",
        "Requested 3 random agents from a set of only 2 agents.",
    ),
    (
        "[distance turtle 99] of patch 0 0",
        "DISTANCE expected input to be an agent but got NOBODY instead.",
    ),
    (
        "[towards turtle 99] of turtle 0",
        "TOWARDS expected input to be an agent but got NOBODY instead.",
    ),
    (
        "[towards turtle 0] of turtle 0",
        "No heading is defined from an agent to itself.",
    ),
    (
        "[towards turtle 0] of turtle 1",
        "No heading is defined from a point (1,1) to that same point.",
    ),
    ("read-from-string \"a\"", "Expected a literal value."),
    ("read-from-string \"\"", "Expected a literal value."),
    ("read-from-string \"3.5a\"", "Illegal number format"),
    (
        "read-from-string \"[1 2\"",
        "No closing bracket for this open bracket.",
    ),
    (
        "read-from-string \"[1 2]0\"",
        "Extra characters after literal.",
    ),
    (
        "0 < (position 1 (list))",
        "The < operator can only be used on two numbers, two strings, or two agents of the same type, but not on a number and a TRUE/FALSE.",
    ),
    (
        "(position 1 (list)) < 0",
        "The < operator can only be used on two numbers, two strings, or two agents of the same type, but not on a TRUE/FALSE and a number.",
    ),
    (
        "0 < \"q\"",
        "The < operator can only be used on two numbers, two strings, or two agents of the same type, but not on a number and a string.",
    ),
    ("but-first \"\"", "but-first got an empty string as input."),
    (
        "distancexy 7 0",
        "You can't use DISTANCEXY in an observer context, because DISTANCEXY is turtle/patch-only.",
    ),
    (
        "count turtles in-radius 2",
        "You can't use IN-RADIUS in an observer context, because IN-RADIUS is turtle/patch-only.",
    ),
    (
        "count turtles-here",
        "You can't use TURTLES-HERE in an observer context, because TURTLES-HERE is turtle/patch-only.",
    ),
];

const COMMANDS: &[(&str, &str)] = &[
    (
        "random-seed 4294967296",
        "4294967296 is not in the allowable range for random seeds (-2147483648 to 2147483647)",
    ),
    (
        "show random 1e20",
        "1.0E20 is too large to be represented exactly as an integer in NetLogo",
    ),
];

#[test]
fn the_fuzz_error_texts_are_netlogos() {
    let mut m = blank(CODE);
    m.run("setup").unwrap();
    for (code, expected) in REPORTERS {
        let got = m
            .report(&format!("try-reporter {code:?}"))
            .unwrap_or_else(|e| panic!("{code}: {e}"));
        let Value::String(got) = got else {
            panic!("{code}: not an error, got {got:?}")
        };
        assert_eq!(got.to_string(), *expected, "{code}");
    }
    for (code, expected) in COMMANDS {
        let got = m
            .report(&format!("try-command {code:?}"))
            .unwrap_or_else(|e| panic!("{code}: {e}"));
        let Value::String(got) = got else {
            panic!("{code}: not a string, got {got:?}")
        };
        assert_eq!(got.to_string(), *expected, "{code}");
    }
}
