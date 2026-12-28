//! The differences the cluster fuzz found between the engine and NetLogo 7.0.4, each program with NetLogo's
//! answer (its error's words, recorded by running the program through its bridge on 2026-12-05, so
//! no NetLogo is needed here). The programs are the fuzz's own, with the model its harness uses; a
//! few more of the same kinds are beside them.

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
    // A name an anonymous procedure defines is not the name used outside it, wherever the
    // undefined name is met.
    (
        r####"random-seed 935473126 setup 2 set res (sublist (filter [ v1 -> (member? v1 (list)) ] (list 4 0 0 0 (v1 * v1))) 0 0)"####,
        "Nothing named V1 has been defined.",
    ),
    (
        r####"random-seed 426 setup 0 set res [] foreach (map [ q_ -> q_ * (ifelse-value (v1 < v1) [ 1 ] [ 0 ]) ] (lput v1 (list v1 v1 -2147483648 (2 / 3)))) [ v1 -> set res lput 0 res ]"####,
        "Nothing named V1 has been defined.",
    ),
    (
        r####"random-seed -1241027428 setup 0 set res [] foreach (map [ v2 -> (v1 - v2) ] (lput v2 (list -2147483648 v1 v2 5))) [ v1 -> set res lput 0 res ]"####,
        "Nothing named V2 has been defined.",
    ),
    (
        r####"random-seed -1141107829 setup 20 set res [] foreach (map [ [v2 v3] -> (remainder v1 359.9) ] (list) (remove-item v1 (list 7 4503599627370496 v1 v1 -2))) [ v1 -> set res lput 17 res ]"####,
        "Nothing named V1 has been defined.",
    ),
    // A word that starts like a number and has a character NetLogo does not allow: what is before
    // the character is judged first.
    (
        "set res (read-from-string (word \"12\" \"\u{c3}\u{84}\u{c3}\u{96}\"))",
        "Illegal number format",
    ),
    (
        "set res (read-from-string (word \"3.5\" \"\u{c3}\u{84}\u{c3}\u{96}\"))",
        "Illegal number format",
    ),
    (
        "set res (read-from-string (word \"-1\" \"\u{c3}\u{84}\u{c3}\u{96}\" \"Zebra\"))",
        "Illegal number format",
    ),
    (
        "set res (read-from-string \"12a\u{84}\")",
        "Illegal number format",
    ),
    (
        "set res (read-from-string \"1.5E\u{84}\")",
        "Illegal number format",
    ),
    (
        "set res (read-from-string (word (word 1e16) \"\u{c3}\u{84}\u{c3}\u{96}\"))",
        "1.0E16\u{c3} is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "set res (read-from-string \"9.953\u{96}\u{c3}\")",
        "This non-standard character is not allowed.",
    ),
    (
        "set res (read-from-string \"12\u{84}\")",
        "This non-standard character is not allowed.",
    ),
    // A number word NetLogo's reader refuses: past what a double holds exactly, by the low 64 bits
    // of its whole part when it is not a long (`NumberParser`).
    (
        r####"random-seed -1213185405 setup 8 set res (read-from-string (word (word 4503599627370496) 9007199254740992))"####,
        "Illegal number format",
    ),
    (
        r####"random-seed 912717319 setup 8 set res (read-from-string (word (word 9007199254740992) (word (precision 999999999999 3)) "a"))"####,
        "Illegal number format",
    ),
    (
        r####"set res (read-from-string (word (word (precision 2.0158847845E7 3)) "3.5" "-1"))"####,
        "2.0158847845E73.5-1 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        r####"random-seed -557049566 setup 8 set res (random-normal (read-from-string (word (word "  " 4503599627370496) (word (precision 4503599627370496 3)))) 2)"####,
        "Illegal number format",
    ),
    (
        "set res (read-from-string (word (word (round 1.0E20) \":\" (1.0E20 * 1.0)) \"\u{c3}\u{84}\u{c3}\u{96}\"))",
        "1.0E20:1.0E20\u{c3} is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        r####"set res (read-from-string "1.5E16a")"####,
        "1.5E16a is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        r####"set res (read-from-string "1.0E64a")"####,
        "Illegal number format",
    ),
    (
        r####"set res 9007199254740992000000000000"####,
        "Illegal number format",
    ),
    (
        r####"set res 99999999999999999999"####,
        "99999999999999999999 is too large to be represented exactly as an integer in NetLogo",
    ),
];

#[test]
fn the_second_sol_fuzz_differences_are_netlogos_answers() {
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
