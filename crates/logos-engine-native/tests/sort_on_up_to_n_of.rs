//! `sort-on` walks the agents in NetLogo's lazily shuffled order, with the key evaluated between fetches (a key that draws random numbers or fails sees the draws made so far), sorts as Java's small-array sort does (the error names the pair compared first), and `up-to-n-of` of at least the set's size is the set itself.
//! Every answer is NetLogo 7.0.4's, recorded by running the same program through its bridge
//! (2026-12-03; an error is the message, or None), so no NetLogo is needed here. Each case is a
//! body for `main` and the procedures it calls, run as `random-seed 42 setup 5` then `main`
//! in a world of radius 4 with five turtles; then the globals `g1` to `g5` as the run left them
//! (`|` between), and the error.

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ g1 g2 g3 g4 g5 ]
directed-link-breed [ arrows arrow ]
turtles-own [ a b m tgt ]
patches-own [ p q ]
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

/// (main's body, other procedures, the error, g1 to g5 as printed).
const CASES: &[(&str, &str, Option<&str>, &str)] = &[
    // rec-key
    (
        r####"set g3 [] set g4 sort-on [rec who + random 1] turtles"####,
        r####"to-report rec [ww]
  set g3 lput ww g3
  report ww
end
"####,
        None,
        r####"9|9|[1 0 4 2 3]|[(turtle 0) (turtle 1) (turtle 2) (turtle 3) (turtle 4)]|turtles"####,
    ),
    // rec-key-random
    (
        r####"set g3 [] set g4 sort-on [rec who + random 3] turtles"####,
        r####"to-report rec [ww]
  set g3 lput ww g3
  report ww
end
"####,
        None,
        r####"9|9|[1 0 4 2 3]|[(turtle 0) (turtle 1) (turtle 2) (turtle 3) (turtle 4)]|turtles"####,
    ),
    // rec-key-patches
    (
        r####"set g3 [] set g4 sort-on [rec pxcor + random 3] patches with [pycor = 0]"####,
        r####"to-report rec [ww]
  set g3 lput ww g3
  report ww
end
"####,
        None,
        r####"9|9|[1 -3 -4 -1 2 3 4 -2 0]|[(patch -3 0) (patch -4 0) (patch -2 0) (patch -1 0) (patch 1 0) (patch 2 0) (patch 0 0) (patch 3 0) (patch 4 0)]|turtles"####,
    ),
    // random-key-order
    (
        r####"set g3 map [ t -> [who] of t ] sort-on [random 1000] turtles"####,
        r####""####,
        None,
        r####"9|9|[3 0 4 1 2]|nobody|turtles"####,
    ),
    // random-float-key
    (
        r####"set g3 map [ t -> [who] of t ] sort-on [random-float 1] turtles"####,
        r####""####,
        None,
        r####"9|9|[4 1 2 0 3]|nobody|turtles"####,
    ),
    // poisson-key
    (
        r####"set g3 map [ t -> [who] of t ] sort-on [random-poisson 1] turtles"####,
        r####""####,
        None,
        r####"9|9|[0 2 1 3 4]|nobody|turtles"####,
    ),
    // err-key
    (
        r####"foreach sort-on [[a] of nobody] turtles [ t -> ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // err-key-who
    (
        r####"foreach sort-on [[who] of nobody] turtles [ t -> ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // err-key-one
    (
        r####"ask n-of 3 turtles [ die ] foreach sort-on [[who] of nobody] turtles [ t -> ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // err-key-with
    (
        r####"foreach sort-on [[who] of nobody] turtles with [ who > 0 ] [ t -> ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // sort-on-ties-draws
    (
        r####"set g3 map [ t -> [who] of t ] sort-on [ 0 ] turtles set g1 random 1000"####,
        r####""####,
        None,
        r####"24|9|[1 0 3 2 4]|nobody|turtles"####,
    ),
    // sort-on-bad-key
    (
        r####"set g3 sort-on [ [who] of one-of turtles ] turtles"####,
        r####""####,
        None,
        r####"9|9|[(turtle 3) (turtle 2) (turtle 1) (turtle 0) (turtle 4)]|nobody|turtles"####,
    ),
    // sort-on-list-key
    (
        r####"set g3 sort-on [ (list who) ] turtles"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a list and a list"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // sort-on-sum-of
    (
        r####"set g3 map [ t -> [who] of t ] sort-on [ sum [pxcor] of turtles + random 3 ] turtles"####,
        r####""####,
        None,
        r####"9|9|[3 1 0 4 2]|nobody|turtles"####,
    ),
    // sort-on-mean-5
    (
        r####"set g3 map [ t -> [who] of t ] sort-on [ mean [5] of other turtles ] turtles"####,
        r####""####,
        None,
        r####"9|9|[1 0 4 2 3]|nobody|turtles"####,
    ),
    // sort-on-sum-pxcor
    (
        r####"set g3 map [ t -> [who] of t ] sort-on [ sum [pxcor] of patches ] turtles"####,
        r####""####,
        None,
        r####"9|9|[1 0 2 3 4]|nobody|turtles"####,
    ),
    // sort-on-one-turtle
    (
        r####"ask n-of 4 turtles [ die ] set g3 map [ t -> [who] of t ] sort-on [ random 5 ] turtles"####,
        r####""####,
        None,
        r####"9|9|[4]|nobody|turtles"####,
    ),
    // up-to-n-set
    (
        r####"set g5 up-to-n-of 9 turtles"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // up-to-n-set-exact
    (
        r####"set g5 up-to-n-of 4 turtles"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 4 turtles)"####,
    ),
    // up-to-n-set-less
    (
        r####"set g5 up-to-n-of 3 turtles"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 3 turtles)"####,
    ),
    // up-to-n-empty
    (
        r####"set g5 up-to-n-of 4 turtles with [ who > 100 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 0 turtles)"####,
    ),
    // up-to-n-ask
    (
        r####"ask turtles [ ask up-to-n-of 9 turtles [ ] ]"####,
        r####""####,
        Some(r####"Only the observer can ASK the set of all turtles."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // up-to-n-patches
    (
        r####"set g5 up-to-n-of 9 patches"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 9 patches)"####,
    ),
    // up-to-n-with
    (
        r####"set g5 up-to-n-of 9 turtles with [ who >= 0 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 5 turtles)"####,
    ),
    // up-to-n-zero
    (
        r####"set g5 up-to-n-of 0 turtles"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 0 turtles)"####,
    ),
    // up-to-n-links
    (
        r####"ask turtle 0 [ create-arrow-to turtle 1 ] set g5 up-to-n-of 5 links"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|links"####,
    ),
    // up-to-n-list
    (
        r####"set g3 up-to-n-of 9 [1 2 3]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // n-of-all
    (
        r####"set g5 n-of 4 turtles"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 4 turtles)"####,
    ),
    // list-list
    (
        r####"set g3 sort-on [ (list who) ] turtles with [ who < 2 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a list and a list"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // num-str
    (
        r####"set g3 sort-on [ ifelse-value (who = 0) [ 1 ] [ "a" ] ] turtles with [ who < 2 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a string and a number"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // str-num
    (
        r####"set g3 sort-on [ ifelse-value (who = 1) [ 1 ] [ "a" ] ] turtles with [ who < 2 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a number and a string"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // num-list
    (
        r####"set g3 sort-on [ ifelse-value (who = 0) [ 1 ] [ [1] ] ] turtles with [ who < 2 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a list and a number"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // bool-bool
    (
        r####"set g3 sort-on [ who = 0 ] turtles with [ who < 2 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a TRUE/FALSE and a TRUE/FALSE"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // nobody-nobody
    (
        r####"set g3 sort-on [ nobody ] turtles with [ who < 2 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on NOBODY and NOBODY"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // turtle-patch
    (
        r####"set g3 sort-on [ ifelse-value (who = 0) [ self ] [ patch-here ] ] turtles with [ who < 2 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a patch and a turtle"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // turtle-turtle
    (
        r####"set g3 sort-on [ self ] turtles with [ who < 2 ]"####,
        r####""####,
        None,
        r####"9|9|[(turtle 0) (turtle 1)]|nobody|turtles"####,
    ),
    // patch-patch
    (
        r####"set g3 sort-on [ patch-here ] turtles with [ who < 2 ]"####,
        r####""####,
        None,
        r####"9|9|[(turtle 1) (turtle 0)]|nobody|turtles"####,
    ),
    // set-set
    (
        r####"set g3 sort-on [ turtles ] turtles with [ who < 2 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on an agentset and an agentset"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // link-link
    (
        r####"ask turtle 0 [ create-arrow-to turtle 1 create-arrow-from turtle 2 ] set g3 sort-on [ self ] links"####,
        r####""####,
        None,
        r####"9|9|[(arrow 0 1) (arrow 2 0)]|nobody|turtles"####,
    ),
    // anon
    (
        r####"set g3 sort-on [ [ -> 1 ] ] turtles with [ who < 2 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on an anonymous reporter and an anonymous reporter"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // three-lists
    (
        r####"set g3 sort-on [ (list who) ] turtles with [ who < 3 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a list and a list"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // one-bad
    (
        r####"set g3 sort-on [ ifelse-value (who = 2) [ [1] ] [ who ] ] turtles with [ who < 4 ]"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a list and a number"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // one-bad-first
    (
        r####"set g3 sort-on [ ifelse-value (who = 3) [ [1] ] [ who ] ] turtles"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a list and a number"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // one-bad-last
    (
        r####"set g3 sort-on [ ifelse-value (who = 0) [ [1] ] [ who ] ] turtles"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a list and a number"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // sort-bad
    (
        r####"set g3 sort (list 1 "a" 2)"####,
        r####""####,
        None,
        r####"9|9|[1 2]|nobody|turtles"####,
    ),
    // sort-lists
    (
        r####"set g3 sort (list [1] [2])"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
    ),
    // sort-bool
    (
        r####"set g3 sort (list true false)"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
    ),
];

#[test]
fn recorded_answers() {
    let mut failures = Vec::new();
    for (body, extra, err, globals) in CASES {
        let code = format!("{CODE}{extra}\nto main\n  {body}\nend\n");
        let mut m = blank(&code);
        let ran = m.run("random-seed 42 setup 5");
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
