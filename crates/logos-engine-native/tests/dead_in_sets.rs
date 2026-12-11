//! A set made for the occasion (`turtles with [ true ]`) that holds turtles that died since: NetLogo shuffles it with the dead members counted and passes them over when fetched, in `ask` and in `of`; the random numbers after are the same (as in Dice Stalagmite).
//! Every answer is NetLogo 7.0.4's, recorded by running the same program through its bridge
//! (2026-12-03; an error is the message, or None), so no NetLogo is needed here. Each case is a
//! body for `main` and the procedures it calls, run as `random-seed 42 setup N` (N turtles, as each
//! case says) then `main` in a world of radius 4; then the globals `g1` to `g5` as the run left them
//! (`|` between), and the error.

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ g1 g2 g3 g4 g5 ]
directed-link-breed [ arrows arrow ]
turtles-own [ a b m tgt ]
patches-own [ p q ]
links-own [ w ]
to init-turtle
  set a random 10
  set b random 5
  set m (list)
  set tgt nobody
end
to setup [ n ]
  clear-all
  resize-world -4 4 -4 4
  reset-ticks
  set g1 9
  set g2 9
  set g3 (list 1 2 3)
  set g4 nobody
  set g5 turtles
  ask patches [ set p random 10 set q 0 ]
  crt n [ init-turtle setxy random-xcor random-ycor ]
end
"#;

/// (main's body, other procedures, the error, g1 to g5 as printed, turtles made by setup).
const CASES: &[(&str, &str, Option<&str>, &str, u32)] = &[
    // ask-d0-of2
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] ask g5 [ set a random 140 ] set g3 [a] of g5"####,
        r####""####,
        None,
        r####"9|9|[96]|nobody|(agentset, 1 turtle)"####,
        2,
    ),
    // ask-d1-of2
    (
        r####"set g5 turtles with [ true ] ask turtle 1 [ die ] ask g5 [ set a random 140 ] set g3 [a] of g5"####,
        r####""####,
        None,
        r####"9|9|[96]|nobody|(agentset, 1 turtle)"####,
        2,
    ),
    // ask-dd-of2
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] ask turtle 1 [ die ] ask g5 [ set a random 140 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 0 turtles)"####,
        2,
    ),
    // ask-all-of2
    (
        r####"set g5 turtles with [ true ] ask turtles [ die ] ask g5 [ set a random 140 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 0 turtles)"####,
        2,
    ),
    // of-d0-of2
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g3 [ random 140 ] of g5"####,
        r####""####,
        None,
        r####"9|9|[96]|nobody|(agentset, 1 turtle)"####,
        2,
    ),
    // with-d0-of2
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g1 count g5 with [ random 3 = 0 ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|(agentset, 1 turtle)"####,
        2,
    ),
    // oneof-d0-of2
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g1 [who] of one-of g5"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|(agentset, 1 turtle)"####,
        2,
    ),
    // count-d0-of2
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g1 count g5 set g2 random 1000"####,
        r####""####,
        None,
        r####"1|497|[1 2 3]|nobody|(agentset, 1 turtle)"####,
        2,
    ),
    // sort-d0-of2
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g3 sort g5 set g2 random 1000"####,
        r####""####,
        None,
        r####"9|497|[(turtle 1)]|nobody|(agentset, 1 turtle)"####,
        2,
    ),
    // nof-d0-of2
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g3 [who] of n-of 1 g5"####,
        r####""####,
        None,
        r####"9|9|[1]|nobody|(agentset, 1 turtle)"####,
        2,
    ),
    // ask-hash-d0-of2
    (
        r####"set g5 turtle-set (list turtle 0 turtle 1) ask turtle 0 [ die ] ask g5 [ set a random 140 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 1 turtle)"####,
        2,
    ),
    // ask-d0-of3
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] ask g5 [ set a random 140 ] set g3 [a] of g5"####,
        r####""####,
        None,
        r####"9|9|[70 52]|nobody|(agentset, 2 turtles)"####,
        3,
    ),
    // ask-d1-of3
    (
        r####"set g5 turtles with [ true ] ask turtle 1 [ die ] ask g5 [ set a random 140 ] set g3 [a] of g5"####,
        r####""####,
        None,
        r####"9|9|[70 52]|nobody|(agentset, 2 turtles)"####,
        3,
    ),
    // ask-d2-of3
    (
        r####"set g5 turtles with [ true ] ask turtle 2 [ die ] ask g5 [ set a random 140 ] set g3 [a] of g5"####,
        r####""####,
        None,
        r####"9|9|[70 52]|nobody|(agentset, 2 turtles)"####,
        3,
    ),
    // ask-dd-of3
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] ask turtle 1 [ die ] ask g5 [ set a random 140 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 1 turtle)"####,
        3,
    ),
    // ask-all-of3
    (
        r####"set g5 turtles with [ true ] ask turtles [ die ] ask g5 [ set a random 140 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 0 turtles)"####,
        3,
    ),
    // of-d0-of3
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g3 [ random 140 ] of g5"####,
        r####""####,
        None,
        r####"9|9|[70 52]|nobody|(agentset, 2 turtles)"####,
        3,
    ),
    // with-d0-of3
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g1 count g5 with [ random 3 = 0 ]"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|(agentset, 2 turtles)"####,
        3,
    ),
    // oneof-d0-of3
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g1 [who] of one-of g5"####,
        r####""####,
        None,
        r####"2|9|[1 2 3]|nobody|(agentset, 2 turtles)"####,
        3,
    ),
    // count-d0-of3
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g1 count g5 set g2 random 1000"####,
        r####""####,
        None,
        r####"2|513|[1 2 3]|nobody|(agentset, 2 turtles)"####,
        3,
    ),
    // sort-d0-of3
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g3 sort g5 set g2 random 1000"####,
        r####""####,
        None,
        r####"9|513|[(turtle 1) (turtle 2)]|nobody|(agentset, 2 turtles)"####,
        3,
    ),
    // nof-d0-of3
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g3 [who] of n-of 1 g5"####,
        r####""####,
        None,
        r####"9|9|[2]|nobody|(agentset, 2 turtles)"####,
        3,
    ),
    // ask-hash-d0-of3
    (
        r####"set g5 turtle-set (list turtle 0 turtle 1) ask turtle 0 [ die ] ask g5 [ set a random 140 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 1 turtle)"####,
        3,
    ),
    // ask-d0-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] ask g5 [ set a random 140 ] set g3 [a] of g5"####,
        r####""####,
        None,
        r####"9|9|[86 134 104 40]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // ask-d1-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 1 [ die ] ask g5 [ set a random 140 ] set g3 [a] of g5"####,
        r####""####,
        None,
        r####"9|9|[86 134 104 40]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // ask-d2-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 2 [ die ] ask g5 [ set a random 140 ] set g3 [a] of g5"####,
        r####""####,
        None,
        r####"9|9|[86 40 55 97]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // ask-d3-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 3 [ die ] ask g5 [ set a random 140 ] set g3 [a] of g5"####,
        r####""####,
        None,
        r####"9|9|[86 55 97 40]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // ask-d4-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 4 [ die ] ask g5 [ set a random 140 ] set g3 [a] of g5"####,
        r####""####,
        None,
        r####"9|9|[40 55 134 86]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // ask-dd-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] ask turtle 1 [ die ] ask g5 [ set a random 140 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 3 turtles)"####,
        5,
    ),
    // ask-all-of5
    (
        r####"set g5 turtles with [ true ] ask turtles [ die ] ask g5 [ set a random 140 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 0 turtles)"####,
        5,
    ),
    // of-d0-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g3 [ random 140 ] of g5"####,
        r####""####,
        None,
        r####"9|9|[104 134 86 40]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // with-d0-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g1 count g5 with [ random 3 = 0 ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // oneof-d0-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g1 [who] of one-of g5"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // count-d0-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g1 count g5 set g2 random 1000"####,
        r####""####,
        None,
        r####"4|219|[1 2 3]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // sort-d0-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g3 sort g5 set g2 random 1000"####,
        r####""####,
        None,
        r####"9|219|[(turtle 1) (turtle 2) (turtle 3) (turtle 4)]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // nof-d0-of5
    (
        r####"set g5 turtles with [ true ] ask turtle 0 [ die ] set g3 [who] of n-of 1 g5"####,
        r####""####,
        None,
        r####"9|9|[1]|nobody|(agentset, 4 turtles)"####,
        5,
    ),
    // ask-hash-d0-of5
    (
        r####"set g5 turtle-set (list turtle 0 turtle 1) ask turtle 0 [ die ] ask g5 [ set a random 140 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 1 turtle)"####,
        5,
    ),
];

#[test]
fn recorded_answers() {
    let mut failures = Vec::new();
    for (body, extra, err, globals, n) in CASES {
        let code = format!("{CODE}{extra}\nto main\n  {body}\nend\n");
        let mut m = blank(&code);
        let ran = m.run(&format!("random-seed 42 setup {n}"));
        assert!(ran.is_ok(), "{body}: setup {ran:?}");
        let ran = m.run("main");
        let got_err = ran.err().map(|e| e.to_string());
        let want_err = err.map(str::to_string);
        let got = match m.report(r#"(word g1 "|" g2 "|" g3 "|" g4 "|" g5)"#) {
            Ok(Value::String(s)) => s.to_string(),
            other => panic!("the globals are {other:?}"),
        };
        if got_err != want_err || got != *globals {
            failures.push(format!(
                "{body}\n   NetLogo: {want_err:?} {globals}\n   native:  {got_err:?} {got}"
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
