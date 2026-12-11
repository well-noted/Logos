//! The differences the cluster fuzz found between the engine and
//! NetLogo 7.0.4, each program with NetLogo's answer (its error's words, recorded by running the
//! program through its bridge on 2026-12-04, so no NetLogo is needed here). The programs are the
//! fuzz's own, with the model its harness uses; a few more of the same kinds are beside them.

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
    // An anonymous procedure's argument named like a name used outside it that nothing defines:
    // the argument is not that name.
    (
        r####"random-seed 963148307 setup 20 set res (item 0 (map [ v3 -> 255 ] (list v3)))"####,
        "Nothing named V3 has been defined.",
    ),
    (
        r####"random-seed 70 setup 2 set res (map [ v1 -> 0 ] (list v1 -7))"####,
        "Nothing named V1 has been defined.",
    ),
    (
        r####"set res (map [ v3 -> v3 ] (list v3))"####,
        "Nothing named V3 has been defined.",
    ),
    (
        r####"set res (map [ x -> 255 ] (list x))"####,
        "Nothing named X has been defined.",
    ),
    (
        r####"set res (filter [ v2 -> true ] (list v2))"####,
        "Nothing named V2 has been defined.",
    ),
    (
        r####"let q 5 set res (map [ v3 -> 255 ] (list v3))"####,
        "Nothing named V3 has been defined.",
    ),
    (
        r####"set res (n-values 3 [ v3 -> 255 ] + v3)"####,
        "Nothing named V3 has been defined.",
    ),
    (
        r####"random-seed -371 setup 8 set res (map [ q_ -> q_ * (item 1e16 (map [ v1 -> 0 ] (map [ q_ -> q_ * v1 ] (list)))) ] (list))"####,
        "There is already a local variable here called Q_",
    ),
    // The error NetLogo meets first: a type error before a name that nothing defines, and the
    // arguments of an anonymous procedure before its body.
    (
        r####"random-seed -1131377420 setup 5 set res (map [ v1 -> 0 ] (sublist ([who] of sort-on [val] turtles) v1 0))"####,
        "OF expected this input to be an agent or agentset, but got a list instead",
    ),
    (
        r####"set res (sublist ([who] of (list 1)) v1 0)"####,
        "OF expected this input to be an agent or agentset, but got a list instead",
    ),
    (
        r####"random-seed -1814622374 setup 2 set res (list 0 (remove-duplicates "") (list -20 0 (10 / 4) v1) (word (length modes (list v2 v2 1.5 15 v2))))"####,
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        r####"random-seed -1878736907 setup 5 set res (remove (word (remove-duplicates "a b c") (lower-case "Hello World")) "true")"####,
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        r####"set res (remove (word (remove-duplicates "a b c") (foo "H")) "true")"####,
        "REMOVE-DUPLICATES expected this input to be a list, but got a string instead",
    ),
    (
        r####"random-seed -960829114 setup 5 set res (list (list) (filter [ v1 -> ((lower-case "a b c") >= "") ] (n-values 2.5 [ 0 -> 3 ])) (list v2 9007199254740992 -0.5 1e-300))"####,
        "Expected a variable name here",
    ),
    // The empty string of a computed value is named for the statement that works it out.
    (
        r####"random-seed 850386146 setup 0 set res (but-last (substring (word (runresult (word "(" 1.5 " + 1)"))) 0 0))"####,
        "set got an empty string as input.",
    ),
    (
        r####"random-seed 1 setup 5 set res (but-last (substring "12" 0 (random-float (2 / 3))))"####,
        "set got an empty string as input.",
    ),
    (
        r####"let q but-last (runresult "\"\"")"####,
        "let got an empty string as input.",
    ),
    // An operator with nothing to its left, first in parentheses.
    (
        r####"random-seed 942109999 setup 8 set res (runresult (word "(" (item 0 (list "" "")) " + 1)"))"####,
        "Missing input on the left.",
    ),
    (
        r####"random-seed -1896692647 setup 2 set res (runresult (word "(" (item 0 (list "" 0 "\"q\"" true)) " + 1)"))"####,
        "Missing input on the left.",
    ),
    (
        r####"set res (runresult "= 1")"####,
        "Missing input on the left.",
    ),
    (r####"set res (+ 1)"####, "Missing input on the left."),
    // A word that starts like a number and is not one.
    (
        r####"set res (runresult (word "(" (word (round 1.5) ":" (1.5 * 1.0)) " + 1)"))"####,
        "Illegal number format",
    ),
    (r####"set res 1.5.5"####, "Illegal number format"),
    (r####"set res 1e999"####, "Number too large"),
    (
        r####"set res (runresult "1.0E999a")"####,
        "Illegal number format",
    ),
    (
        r####"set res 9007199254740993a"####,
        "9007199254740993a is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        r####"set res (runresult "1.5E16a")"####,
        "1.5E16a is too large to be represented exactly as an integer in NetLogo",
    ),
    // A character NetLogo does not allow is its first error, and in a number word it comes before
    // the number's.
    (
        "random-seed 390750802 setup 0 set res (runresult (word \"(\" (item 1 (list \"Zebra\" \"\u{c3}\u{84}\u{c3}\u{96}\")) \" + 1)\"))",
        "This non-standard character is not allowed.",
    ),
    (
        "set res (runresult \"\u{c3}\u{84}\")",
        "This non-standard character is not allowed.",
    ),
    (
        "random-seed 187 setup 2 set res (read-from-string (reverse (word \"\u{c3}\u{84}\u{c3}\u{96}\" 359.9)))",
        "This non-standard character is not allowed.",
    ),
];

#[test]
fn the_sol_fuzz_differences_are_netlogos_answers() {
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
