//! The differences the cluster fuzz found between the engine
//! and NetLogo 7.0.4, each program with NetLogo's answer (its error's words, recorded by running the
//! program through its bridge on 2026-12-05, so no NetLogo is needed here). The programs are the
//! fuzz's own, with the model its harness uses; a few more of the same kinds are beside them. (A
//! further one, a number's text, is in `number_text.rs`.)

mod common;

use common::blank;

const CODE: &str = "globals [ res ]
turtles-own [ val ]
patches-own [ pv ]
to setup [ n ]
  clear-all
  crt n [ setxy random-xcor random-ycor set val random 100 ]
  ask patches [ set pv random 50 ]
  set res 0
end";

const CASES: &[(&str, &str)] = &[
    // An undefined name in code that the re-reading cuts short must not give an error of its own
    // (`precision 0` without its second input).
    (
        r####"random-seed 1 setup 1 set res (sublist (map [ q_ -> q_ * (precision v1 3) ] (list v1 -2147483648 (random 100))) 0 (distancexy v1 0))"####,
        "Nothing named V1 has been defined.",
    ),
    (
        r####"set res (sublist (map [ q_ -> q_ * (precision v1 3) ] (list v1 -2147483648 (random 100))) 0 1)"####,
        "Nothing named V1 has been defined.",
    ),
    // The empty string a computed value gives: the statement names it unless a parent that names
    // its argument is above the primitive, when the argument it came through does.
    (
        r####"random-seed 1 setup 1 set res (member? "" (but-first (substring "" (ifelse-value (2147483647 < 0) [1] [0]) 0)))"####,
        "but-first got an empty string as input.",
    ),
    (
        r####"set res (member? "" (but-first (item 0 (list "" (random 1)))))"####,
        "but-first got an empty string as input.",
    ),
    (
        r####"set res (but-first (substring "" (ifelse-value (2147483647 < 0) [1] [0]) 0))"####,
        "set got an empty string as input.",
    ),
    (
        r####"set res (member? "" (word (but-first (item 0 (list "" (random 1))))))"####,
        "word got an empty string as input.",
    ),
    (
        r####"set res (word (member? "" (but-first (item 0 (list "" (random 1))))))"####,
        "but-first got an empty string as input.",
    ),
    (
        r####"set res (reverse (but-last (item 0 (list "" (random 1)))))"####,
        "but-last got an empty string as input.",
    ),
    (
        r####"set res (length (but-first (item 0 (list "" (random 1)))))"####,
        "set got an empty string as input.",
    ),
    (
        r####"set res (list (substring (bf (item 0 (list "" (random 1)))) 0 0))"####,
        "bf got an empty string as input.",
    ),
    (
        r####"set res (ifelse-value true [ (but-first (item 0 (list "" (random 1)))) ] [ 0 ])"####,
        "but-first got an empty string as input.",
    ),
    (
        r####"set res (but-first (reverse (but-first (item 0 (list "" (random 1))))))"####,
        "but-first got an empty string as input.",
    ),
];

#[test]
fn the_third_sol_fuzz_differences_are_netlogos_answers() {
    let mut failures = Vec::new();
    for (command, want) in CASES {
        let mut m = blank(CODE);
        let got = m.run(command).err().map(|e| e.to_string());
        // The error says where it is (" (at 12..15)") after the words.
        let words = got.as_deref().map(|g| g.split(" (at ").next().unwrap_or(g));
        if words != Some(*want) {
            failures.push(format!(
                "{command}\n   NetLogo: {want}\n   native:  {got:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        CASES.len(),
        failures.join("\n")
    );
}
