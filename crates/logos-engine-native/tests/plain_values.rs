//! Numbers and true or false set over each other, and over strings, lists and agents, where
//! variables, globals and locals are kept, in procedures that have become machine code: the
//! same world and the same errors as the tree gives, step by step.

#![cfg(feature = "jit")]

mod common;

use logos_engine_native::Model;

const CODE: &str = r#"globals [ log-of-errors total flag thing row held direction table ]
patches-own [ on? mixed next? there ]
turtles-own [ alive? held-by any-value mate den rules way ]
links-own [ strong? ]
to setup
  clear-all
  set flag true
  set thing 3
  set row max-pycor
  set held "text"
  set direction "Right"
  set table (list (list 1 true "a") (list 2 false "b") (list 3 nobody "c"))
  ask patches [ set on? random-float 100 < 40 set next? false set there one-of neighbors ]
  create-turtles 12 [
    setxy random-xcor random-ycor
    set alive? who > 4
    set rules (list 1 2 3)
    set way "--"
    set den patch-here
  ]
  ask turtles [ set mate one-of other turtles ]
  ask turtles with [ who < 4 ] [ create-links-with other turtles with [ who < 4 ] [ set strong? true ] ]
  reset-ticks
end
to try [ which ]
  carefully [ attempt which ] [ set log-of-errors (word which ": " error-message) ]
end
to rule
  let left-on? [on?] of patch-at -1 0
  let right-on? [on?] of patch-at 1 0
  let new-value (left-on? and not right-on? and (random-float 100) < 80) or
    ((not left-on?) and on? and right-on?) or (random-float 100) < 5
  ask patch-at 0 -1 [ set on? new-value ]
end
to-report as-number [ b ]
  ifelse b [ report 1 ] [ report 0 ]
end
to-report shade [ p ]
  report [ pcolor ] of p + 0.5
end
to-report as-angle [ d ]
  if d = "--" [ report 0 ]
  if d = "Right" [ report 90 ]
  if "Backwards" = d [ report 180 ]
  if d != "Left" [ report who ]
  report 270
end
to choose-way [ n ]
  set way item n (list "--" "Right" "Backwards" "Left" "a longer word than eight" 7)
  if way = "a longer word than eight" [ set way "a longer word than nine!" ]
end
to flip
  let kept on?
  set on? mixed
  set mixed kept
  set kept 4
  set kept kept > 3
  set next? kept
end
to attempt [ which ]
  if which = 0 [ ask patches with [ pycor = row ] [ rule ] set row row - 1 if row <= min-pycor [ set row max-pycor ] ]
  if which = 1 [ ask patches [ set mixed on? if mixed [ set mixed pxcor ] ] ]
  if which = 2 [ ask patches [ set next? mixed ] ]
  if which = 3 [ ask patches [ if pxcor > 2 [ set mixed "a string" ] if pxcor < -2 [ set mixed (list pxcor true) ] ] ]
  if which = 4 [ ask patches [ set mixed pycor > 1 ] ]
  if which = 5 [ ask patches [ set total total + as-number on? ] ]
  if which = 6 [ ask turtles [ set alive? not alive? set any-value alive? if any-value [ set any-value who ] ] ]
  if which = 7 [ ask turtles [ set any-value mate ] ask turtles [ set any-value who > 3 ] ]
  if which = 8 [ ask turtles [ set flag alive? set thing flag if thing [ set thing who ] set held thing ] ]
  if which = 9 [ ask turtles [ set held one-of (list "a" 2 true nobody) ] ask turtles [ set held xcor > 0 ] ]
  if which = 10 [ ask turtles [ let here-on? [on?] of patch-here ask patch-here [ set mixed here-on? set pcolor 15 ] ] ]
  if which = 11 [ ask turtles [ let what any-value ask patch-ahead 1 [ set mixed what set next? flag ] ] ]
  if which = 12 [ ask patches [ if next? [ set pcolor pcolor + 1 ] ] ]
  if which = 13 [ ask patches [ let p one-of neighbors set total total + shade p + [ pcolor ] of p ] ]
  if which = 14 [ ask turtles [ let h den if [ pcolor ] of h > 20 [ set den patch-here ] set total total + [ pxcor ] of h ] ]
  if which = 15 [ ask turtles [ let m mate if [ alive? ] of m [ rt 5 ] set total total + [ heading ] of m ] ]
  if which = 16 [ ask turtles [ let m mate set total total + [ alive? ] of m ] ]
  if which = 17 [ ask patches [ let a one-of (list patch-at 1 0 one-of turtles) set total total + [ pcolor ] of a ] ]
  if which = 18 [ ask patches [ flip ] ]
  if which = 19 [ ask links [ set strong? not strong? if strong? [ set color red ] set strong? length [ who ] of both-ends > 1 ] ]
  if which = 20 [ ask patches [ set on? [ on? ] of there ] ]
  if which = 21 [ ask patches [ set on? pxcor mod 3 = 1 set there one-of neighbors4 ] ]
  if which = 22 [ ask patches [ set total total + [ pcolor ] of patch-at 1.5 -0.5 + [ pcolor ] of patch-at -40 3 ] ]
  if which = 23 [ if ticks mod 9 = 8 [ ask one-of turtles [ die ] crt 1 [ set alive? true set mate self set den patch 0 0 ] ] tick ]
  if which = 24 [ let w 0 repeat 40 [ ask one-of patches [ ifelse is-number? w [ set w on? ] [ set w pxcor ] set mixed w ] ] ]
  if which = 25 [ ask patches [ set pcolor on? ] ]
  if which = 26 [ ask patches [ let c mixed ask patch-at 1 1 [ set pcolor c ] ] ]
  if which = 27 [ ask turtles [ set rules fput alive? list (as-angle way) (as-angle direction) set any-value first rules ] ]
  if which = 28 [ ask turtles [ rt item 1 rules set total total + last rules if item 2 rules > 100 [ lt 3 ] ] ]
  if which = 29 [ ask turtles [ choose-way (who + ticks) mod 6 ] ]
  if which = 30 [ ask turtles [ let i who mod 3 set thing item i table set any-value item 2 item i table set held item 1 item i table ] ]
  if which = 31 [ ask turtles [ let i who mod 4 set total total + item 0 item i table ] ]
  if which = 32 [ ask turtles [ let i who mod 2 while [ item i rules != item 1 rules ] [ set i i + 1 ] set total total + i ] ]
  if which = 33 [ ask turtles [ set any-value first way set held-by last way set held first item 1 table ] ]
  if which = 34 [ set direction one-of (list "Left" "Right" "Up" 5 nobody) ask turtles [ if direction = "Left" [ rt 9 ] if way != "Right" [ rt 1 ] ] ]
  if which = 35 [ ask turtles [ set rules but-last rules ] ask turtles [ set total total + first rules + last rules ] ]
  if which = 36 [ ask turtles [ set rules [] ] ask turtles [ set total total + 1 set any-value last rules ] ]
  if which = 37 [ ask turtles [ set rules (list 1 2 3) ] ask turtles [ set any-value item who rules ] ]
end
"#;

/// What every agent holds, and the last error.
const STATE: &str = "(word log-of-errors total flag thing row held direction \
    map [ t -> [ (list who xcor ycor heading color alive? held-by any-value mate den rules way) ] of t ] \
        sort turtles \
    map [ l -> [ (list color strong?) ] of l ] sort links \
    map [ p -> [ (list pcolor on? mixed next? there) ] of p ] sort patches random 1000000)";

fn states(m: &mut Model, rounds: usize) -> Vec<String> {
    m.run("random-seed 5 setup").unwrap();
    let mut found = Vec::new();
    for round in 0..rounds {
        for which in 0..=37 {
            m.run(&format!("try {which}")).unwrap();
            if round % 9 == 0 || which == 37 {
                found.push(format!("{round} {which} {:?}", m.report(STATE).unwrap()));
            }
        }
    }
    found
}

#[test]
fn numbers_and_truths_are_set_as_the_tree_sets_them() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut tree = common::blank(CODE);
    tree.set_jit(false).unwrap();
    let expected = states(&mut tree, 30);
    let mut m = common::blank(CODE);
    m.set_jit(true).unwrap();
    for pass in 0..3 {
        for (got, want) in states(&mut m, 30).iter().zip(&expected) {
            assert!(got == want, "pass {pass}\n got {got}\nwant {want}");
        }
        jit_wait_idle();
    }
}
