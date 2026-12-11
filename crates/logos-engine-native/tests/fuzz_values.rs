//! Class (a) of the differential fuzz run: programs whose values or random
//! generator state differed from NetLogo 7.0.4. Each case is run in the fuzz harness's model (an
//! 11 by 11 world that wraps, turtles with `val`, patches with `pv`), and `(word res)` and the
//! generator state after it are compared with what NetLogo 7.0.4 headless answered for the same
//! program. No NetLogo is
//! needed at test time.

mod common;

use common::with_big_stack;
use logos_engine_native::{Interface, Model, Topology, Value};

const CODE: &str = "globals [ res ]
turtles-own [ val ]
patches-own [ pv ]
to setup [ n ]
  clear-all
  crt n [ setxy random-xcor random-ycor set val random 100 ]
  ask patches [ set pv random 50 ]
  set res 0
end";

/// (program, NetLogo's `(word res)`, and when recorded NetLogo's `random 2147483647` and
/// `random-float 1` after it and after `sum [pv] of patches`, as the probe asked for them).
const CASES: &[(&str, &str, Option<&str>)] = &[
    // `random` past 2^53 fails before drawing; up to 2^53 it draws.
    (
        "random-seed 5 setup 3 carefully [ set res random 1e16 ] [ set res error-message ]",
        "1.0E16 is too large to be represented exactly as an integer in NetLogo",
        Some("97818619 0.8889285398506684"),
    ),
    (
        "random-seed 5 setup 3 carefully [ set res random -1e16 ] [ set res error-message ]",
        "-1.0E16 is too large to be represented exactly as an integer in NetLogo",
        Some("97818619 0.8889285398506684"),
    ),
    (
        "random-seed 5 setup 3 set res random 4503599627370496",
        "2704997165635625",
        Some("567825143 0.7139590647776765"),
    ),
    (
        "random-seed 5 setup 3 set res random -9007199254740992",
        "-2704997165635625",
        Some("567825143 0.7139590647776765"),
    ),
    (
        "random-seed 5 setup 3 set res random 9007199254740991",
        "2704997165635988",
        Some("567825143 0.7139590647776765"),
    ),
    (
        "random-seed 5 setup 3 set res random 9007199254740991.5",
        "2704997165635625",
        Some("567825143 0.7139590647776765"),
    ),
    // `n-of` and `up-to-n-of` with a negative whole count fail before drawing.
    (
        "random-seed 5 setup 3 carefully [ set res n-of -1 [] ] [ set res error-message ]",
        "First input to N-OF can't be negative.",
        Some("97818619 0.8889285398506684"),
    ),
    (
        "random-seed 5 setup 3 carefully [ set res n-of -1 no-turtles ] [ set res error-message ]",
        "First input to N-OF can't be negative.",
        Some("97818619 0.8889285398506684"),
    ),
    (
        "random-seed 5 setup 3 carefully [ set res up-to-n-of -1 patches ] [ set res error-message ]",
        "First input to UP-TO-N-OF can't be negative.",
        Some("97818619 0.8889285398506684"),
    ),
    (
        "random-seed 5 setup 3 carefully [ set res up-to-n-of -1 [1 2 3] ] [ set res error-message ]",
        "First input to UP-TO-N-OF can't be negative.",
        Some("97818619 0.8889285398506684"),
    ),
    (
        "random-seed 5 setup 3 set res n-of -0.5 [1 2]",
        "[]",
        Some("97818619 0.8889285398506684"),
    ),
    // `random-normal` with a negative deviation fails after both inputs, before drawing.
    (
        "random-seed 5 setup 3 carefully [ set res random-normal 0 -1 ] [ set res error-message ]",
        "random-normal's second input can't be negative.",
        Some("97818619 0.8889285398506684"),
    ),
    (
        "random-seed 5 setup 3 carefully [ set res random-normal (random-float 1) -1 ] [ set res error-message ]",
        "random-normal's second input can't be negative.",
        Some("567825143 0.7139590647776765"),
    ),
    (
        "random-seed 5 setup 3 carefully [ set res random-normal -1 (random-float -1) ] [ set res error-message ]",
        "random-normal's second input can't be negative.",
        Some("567825143 0.7139590647776765"),
    ),
    (
        "random-seed 5 setup 3 set res random-normal 0 -0.0",
        "0",
        Some("445925844 0.2651126682264572"),
    ),
    // `count s` against a written number with a fraction: its whole part.
    (
        "random-seed -1 setup 5 diffuse pv 0.5 ask patches [ set pv pv * random-float (ifelse-value ((count turtles in-radius (min (list 30 (abs 3.14159)))) < 0.5) [ 1 ] [ 0 ]) ] set res (list sum [pv] of patches max [pv] of patches)",
        "[0 0]",
        Some("997665575 0.011854430162692386"),
    ),
    (
        "random-seed -1 setup 0 set res count turtles = 0.5",
        "true",
        None,
    ),
    (
        "random-seed -1 setup 0 set res count turtles < 0.5",
        "false",
        None,
    ),
    (
        "random-seed -1 setup 0 set res 0.5 > count turtles",
        "false",
        None,
    ),
    (
        "random-seed -1 setup 0 set res count turtles > -0.5",
        "false",
        None,
    ),
    (
        "random-seed -1 setup 0 set res count turtles != 0.5",
        "false",
        None,
    ),
    (
        "random-seed -1 setup 0 set res count turtles <= 0.5",
        "true",
        None,
    ),
    (
        "random-seed -1 setup 0 set res count turtles >= 0.5",
        "false",
        None,
    ),
    (
        "random-seed -1 setup 0 set res count turtles = (- 0.5)",
        "false",
        None,
    ),
    (
        "random-seed -1 setup 0 set res count turtles = 0.5 + 0",
        "false",
        None,
    ),
    (
        "random-seed -1 setup 0 let x 0.5 set res count turtles < x",
        "true",
        None,
    ),
    (
        "random-seed 1 setup 0 set res [count turtles-here = 0.5] of patch 0 0",
        "true",
        None,
    ),
    (
        "random-seed 1 setup 0 set res [count other turtles-here = 0.5] of patch 0 0",
        "false",
        None,
    ),
    (
        "random-seed 1 setup 0 set res [count turtles with [val > 1] = 0.5] of patch 0 0",
        "false",
        None,
    ),
    (
        "random-seed 1 setup 0 set res [count patches with [pxcor = 99] = 0.5] of patch 0 0",
        "true",
        None,
    ),
    (
        "random-seed 1 setup 0 set res [count turtles in-radius 2 = 0.5] of patch 0 0",
        "true",
        None,
    ),
    (
        "random-seed 1 setup 2 set res count turtles = 2.0000001",
        "true",
        None,
    ),
    (
        "random-seed 1 setup 2 set res count turtles = 1.9999999",
        "false",
        None,
    ),
];

#[test]
fn class_a_cases_match_netlogo() {
    with_big_stack(|| {
        let topology = Topology::new((-5, 5), (-5, 5), true, true).unwrap();
        let mut differ = Vec::new();
        for (program, want, want_rng) in CASES {
            let mut m = Model::new(
                common::language(),
                &[CODE],
                &Interface::default(),
                topology,
                0,
            )
            .unwrap();
            if let Err(e) = m.run(program) {
                differ.push(format!("{program}\n  native error {e}"));
                continue;
            }
            let text = |m: &mut Model, r: &str| match m.report(r) {
                Ok(Value::String(s)) => s.to_string(),
                other => format!("{other:?}"),
            };
            let got = text(&mut m, "(word res)");
            if got != *want {
                differ.push(format!("{program}\n  NetLogo {want}\n  native  {got}"));
            }
            if let Some(want_rng) = want_rng {
                // The probe asked for this between `res` and the generator state.
                m.report("sum [pv] of patches").unwrap();
                let got = text(&mut m, "(word random 2147483647 \" \" random-float 1)");
                if got != *want_rng {
                    differ.push(format!(
                        "{program}\n  NetLogo generator {want_rng}\n  native generator  {got}"
                    ));
                }
            }
        }
        assert!(differ.is_empty(), "{}", differ.join("\n"));
    });
}
