//! Differential fuzz: `distancexy` of a point too far away.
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

/// `distancexy` squares its offsets, so a point too far away is a distance of infinity, which NetLogo
/// refuses (1.34E154 is the last that isn't).
const HUGE: &[(&str, &str)] = &[
    (
        "ask patch 0 0 [ set res (distancexy 1e300 0.1) ]",
        "math operation produced a number too large for NetLogo",
    ),
    ("ask patch 0 0 [ set res (distancexy 1e150 0) ]", "no error"),
    (
        "ask patch 0 0 [ set res (distancexy 1.34e154 0) ]",
        "no error",
    ),
    (
        "ask patch 0 0 [ set res (distancexy 1.35e154 0) ]",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "ask patch 0 0 [ set res (distancexy 1e154 1e154) ]",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "ask patch 0 0 [ set res (distancexy 0 -1e300) ]",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "ask turtle 0 [ set res (distancexy 1e155 3.5) ]",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "ask turtle 0 [ set res (distancexy 1e153 3.5) ]",
        "no error",
    ),
    (
        "ask turtle 0 [ set res (substring \"true\" (distancexy 0 1e300) 45) ]",
        "math operation produced a number too large for NetLogo",
    ),
];

#[test]
fn a_distancexy_too_large_for_netlogo_is_refused() {
    let mut m = blank(CODE);
    m.run("setup").unwrap();
    for (code, expected) in HUGE {
        assert_eq!(caught(&mut m, code), *expected, "{code}");
    }
}
