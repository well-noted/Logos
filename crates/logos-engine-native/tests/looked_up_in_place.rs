//! Items taken from a list by an index worked out on the way, `[ ... ] of patch x y`, and `any?`
//! of the turtles nearby whose variable is true or false: compiled code gives the value, or the
//! error's text, that the tree gives, and leaves the same agents and the same next random number.

mod common;

use common::blank;
use logos_engine_native::{Model, Value};

const CODE: &str = r#"globals [ table words calls ]
breed [ dogs dog ]
breed [ cats cat ]
undirected-link-breed [ ropes rope ]
directed-link-breed [ wires wire ]
turtles-own [ up? odd ]
dogs-own [ bark? ]
patches-own [ on? level ]
to setup
  clear-all
  set table [ 3 1 4 1 5 9 2 6 ]
  set words [ 1 "two" true [ 4 ] ]
  ask patches [ set on? (pxcor + pycor) mod 3 = 0 set level pxcor * 10 + pycor ]
  create-dogs 12 [ set up? who mod 4 = 0 set odd who mod 2 = 1 set bark? who < 6 setxy who mod 3 0 ]
  create-cats 8 [ set up? false set odd who mod 2 = 1 setxy who mod 5 1 ]
  ask dogs [ create-ropes-with n-of 3 cats create-wires-to n-of 2 other dogs ]
  reset-ticks
end

to-report binary [ digits ]
  let s 0
  let i 0
  let n length digits
  while [ i < n ] [
    set s s + (2 ^ i) * ((item (n - i - 1) digits) mod 2)
    set i i + 1
  ]
  report s
end
to-report from-table [ from by ]
  let s 0
  let i 0
  while [ i < 4 ] [
    set s s * 10 + item (from + i * by) table
    set i i + 1
  ]
  report s
end
to-report from-words [ k ]
  let s 0
  repeat 2 [ set s s + item (k * 1) words ]
  report s
end
to-report from-value [ v k ]
  let s 0
  repeat 2 [ set s s - item (k + 0) v ]
  report s
end
to-report turned
  set table but-first table
  set calls calls + 1
  report 1
end
to-report from-turned
  let s 0
  repeat 3 [ set s s * 10 + item (turned + 0) table ]
  report (list s table calls)
end
to-report item-of-item
  let i 0
  let s 0
  while [ i < 4 ] [ set s s + item (item (i + 0) table - 1) table set i i + 1 ]
  report s
end

to-report as-number [ b ] ifelse b [ report 1 ] [ report 0 ] end
to-report row [ x y ]
  let out []
  set out lput ([ as-number on? ] of patch x y) out
  set out lput ([ as-number on? ] of patch (x + 1) y) out
  set out lput ([ level + 1 ] of patch (x + 0.4) (y - 0.4)) out
  set out lput ([ level > [ level ] of myself ] of patch (x + 2) y) out
  set out lput ([ (word self myself) ] of patch x (y + 1)) out
  set out lput ([ on? ] of patch x y) out
  report out
end
to-report drawn-there [ x ] report [ random 100 + level ] of patch x x end
to-report level-there [ x ] report [ as-number (level > 3) ] of patch x x end
to-report word-there [ x ] report [ as-number level ] of patch x 0 end

to-report flags
  report (list
    any? link-neighbors with [ up? ]
    any? link-neighbors with [ not up? ]
    any? rope-neighbors with [ odd ]
    any? out-wire-neighbors with [ not odd ]
    any? in-wire-neighbors with [ up? ]
    any? other turtles-here with [ up? ]
    any? turtles-here with [ not odd ]
    any? (turtles-on neighbors) with [ up? ]
    any? (turtles in-radius 1.5) with [ not up? ]
    any? (other dogs in-radius 2) with [ odd ]
    any? turtles-here with [ on? ])
end
to-report barks report any? link-neighbors with [ bark? ] end
to-report barks-out report any? out-wire-neighbors with [ not bark? ] end

to-report q1 report map [ x -> binary x ] [ [] [ 1 ] [ 1 0 1 1 ] [ 0 3 5.5 -1 ] ] end
to-report q2 report binary [ 1 "a" 0 ] end
to-report q3 report binary (list 1 2 nobody) end
to-report q4 report (list from-table 0 1 from-table 7 -2 from-table 0.9 1.1 from-table -0.5 1) end
to-report q5 report from-table 5 1 end
to-report q6 report from-table -1 1 end
to-report q7 report from-words 0 end
to-report q8 report from-words 1 end
to-report q9 report from-words 2 end
to-report q10 report from-words 3 end
to-report q11 report from-words 4 end
to-report q12 report from-value "123" 1 end
to-report q13 report from-value 5 0 end
to-report q14 report from-value [ 7 8 ] 1 end
to-report q15 report from-value [] 0 end
to-report q16 report from-turned end
to-report q17 report item-of-item end
to-report q18 report [ row 0 0 ] of turtles end
to-report q19 report [ row pxcor (pycor + 1) ] of patches with [ abs pxcor < 3 and pycor = 0 ] end
to-report q20 report [ row max-pxcor 0 ] of dogs end
to-report q21 report [ row 0 (max-pycor + 3) ] of dogs end
to-report q22 report [ drawn-there who ] of turtles end
to-report q23 report [ level-there who ] of turtles end
to-report q24 report [ word-there 2 ] of turtles end
to-report q25 report [ drawn-there "a" ] of turtles end
to-report q26 report [ flags ] of turtles end
to-report q27 ask n-of 4 turtles [ set up? 1 ] report [ flags ] of cats end
to-report q28 report [ barks ] of cats end
to-report q29 report [ barks ] of dogs end
to-report q30 report [ barks-out ] of dogs end
to-report q31 ask cats [ if any? link-neighbors with [ up? ] [ set up? true ] ] report [ up? ] of turtles end
to-report q32
  ask dogs [ create-wires-to other turtles ]
  ask links [ set color who-of-end + random 5 ]
  report [ color ] of links
end
to-report who-of-end report [ who ] of end1 end
"#;

const QUESTIONS: usize = 32;

fn shown(r: Result<Value, impl std::fmt::Display>) -> String {
    match r {
        Ok(v) => format!("value {v:?}"),
        Err(e) => format!("error {e}"),
    }
}

fn asked(m: &mut Model, q: usize) -> String {
    m.run("random-seed 41 setup").unwrap();
    let answer = shown(m.report(&format!("q{q}")));
    let after = shown(m.report("(list [ up? ] of turtles table calls random 100000)"));
    format!("{answer} {after}")
}

#[cfg(feature = "jit")]
#[test]
fn what_is_looked_up_is_what_the_tree_finds() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut tree = blank(CODE);
    tree.set_jit(false).unwrap();
    let mut m = blank(CODE);
    m.set_jit(true).unwrap();
    let mut differ = Vec::new();
    for q in 1..=QUESTIONS {
        let expected = asked(&mut tree, q);
        for round in 0..50 {
            let got = asked(&mut m, q);
            if got != expected {
                differ.push(format!("q{q}, ask {round}: {got} for {expected}"));
                break;
            }
            jit_wait_idle();
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
}

/// Answers worked out by hand, and which questions fail: two models that both fail to start
/// would agree.
#[test]
fn the_questions_ask_what_they_say() {
    let mut m = blank(CODE);
    m.run("random-seed 41 setup").unwrap();
    for ask in [
        "q1 = [ 0 1 11 8 ]",
        "q4 = [ 3141 6911 3415 3314 ]",
        "q7 = 2",
        "q14 = -16",
        "q17 = 4 + 3 + 1 + 3",
        "[ first row 0 0 ] of dog 0 = 1",
        "[ item 2 row 1 2 ] of dog 0 = 13",
        "[ any? link-neighbors with [ bark? ] ] of cat 12 = any? ([ link-neighbors ] of cat 12) with [ who < 6 ]",
    ] {
        let answer = m.report(ask);
        assert!(
            matches!(answer, Ok(Value::Boolean(true))),
            "{ask}: {}",
            shown(answer)
        );
    }
    let failing: Vec<usize> = (1..=QUESTIONS)
        .filter(|q| asked(&mut m, *q).starts_with("error"))
        .collect();
    assert_eq!(
        failing,
        [2, 3, 5, 6, 8, 9, 10, 11, 12, 13, 15, 24, 25, 27, 29],
    );
}
