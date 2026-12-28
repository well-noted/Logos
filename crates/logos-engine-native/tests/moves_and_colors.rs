//! Turtles moved and turned, colors set, items of constant lists taken, patches nearby read
//! and reporters called as conditions, in procedures that have become machine code: the same
//! world and the same errors as the tree gives, step by step, in a world that wraps and in one
//! that doesn't.

#![cfg(feature = "jit")]

mod common;

use logos_engine_native::Model;

const CODE: &str = r#"globals [ log-of-errors n turn-color gone ]
turtles-own [ turn mark ]
patches-own [ depth name ]
undirected-link-breed [ ropes rope ]
to setup
  clear-all
  ask patches [ set depth pxcor * 3 - pycor set name "none" if pxcor = 2 [ set depth "deep" ] ]
  create-turtles 12 [ setxy random-xcor random-ycor set turn who set mark "m" ]
  create-ropes-between
  set n 0
  set gone 150
end
to create-ropes-between
  ask turtle 0 [ create-ropes-with other turtles ]
end
to try [ which ]
  set turn-color item (random 4) [ 55 65.5 -3 "none" ]
  carefully [ attempt which ] [ set log-of-errors (word which ": " error-message) ]
end
to attempt [ which ]
  ask turtles [
    if which = 0 [ fd 1 rt 15 lt turn bk 0.25 ]
    if which = 1 [ rt random 50 lt random 50 fd random-float 2 ]
    if which = 2 [ setxy (xcor + item (floor (heading / 60)) [0 1 1 0 -1 -1]) (ycor + 0.5) ]
    if which = 3 [ rt one-of [-60 0 0 60] set color color + 37.5 ]
    if which = 4 [ set color -5 set color color - 0.1 set pcolor color ]
    if which = 5 [ set pcolor 1000000.25 set size size + 0.1 set color scale-color red turn 0 12 ]
    if which = 6 [ set color [ 10 20 30 ] set pcolor [ 1 2 3 ] ]
    if which = 7 [ set color 15 set pcolor 25 set label turn ]
    if which = 8 [ if [pcolor] of patch-ahead 1 = 25 [ rt 45 ] ]
    if which = 9 [ if [depth] of patch-at 1 0 > 0 [ lt 45 ] set turn [depth] of patch-at 0 -1 ]
    if which = 10 [ set turn [pxcor] of patch-right-and-ahead 45 1.5 + [pycor] of patch-left-and-ahead 45 1 ]
    if which = 11 [ if wet? 90 and not wet? 0 [ fd 0.5 ] ]
    if which = 12 [ set turn item turn [ 5 6 7 ] ]
    if which = 13 [ fd mark ]
    if which = 14 [ set color mark ]
    if which = 15 [ rt item who [ 1 2 3 ] ]
    if which = 16 [ if odd-answer? [ fd 1 ] ]
    if which = 17 [ set turn who ]
    if which = 18 [ setxy (xcor + 3) (ycor - 3) ]
    if which = 19 [ setxy mark 0 ]
    if which = 21 [ ask patch-here [ set pcolor 35 ] ask patch-ahead 1 [ set depth 4 set pcolor turn-color ] ]
    if which = 22 [ let c who ask patch-at 1 1 [ set pcolor c set depth c ] ask patch-at 0 0 [ set name c ] ]
    if which = 23 [ ask patch-right-and-ahead 20 1 [ set pcolor turn-color + 0 ] ask patch-here [ set pcolor gone ] ]
    if which = 24 [ ask patch-left-and-ahead 20 3 [ set name turn-color set pcolor turn-color ] ]
    if which = 20 [ set turn -0.5 set turn item turn [ 5 6 7 ] ]
  ]
  ask patches [
    if which = 0 [ set pcolor (pcolor + 1) ]
    if which = 3 [ set depth [pcolor] of patch-at 0 1 ]
    if which = 9 [ if [name] of patch-at 1 0 = "none" [ set pcolor depth-or-0 ] ]
    if which = 17 [ set depth pxcor * 3 - pycor ]
  ]
  ask ropes [
    if which = 0 [ set color gray + 2 ]
    if which = 3 [ set color color + 100 set thickness 0.5 ]
    if which = 6 [ set color [ 9 8 7 ] ]
  ]
end
to-report depth-or-0
  report ifelse-value is-number? depth [ depth ] [ 0 ]
end
to-report wet? [ angle ]
  report 25 = [pcolor] of patch-right-and-ahead angle 1
end
to-report odd-answer?
  if who > 5 [ report 7 ]
  report who > 2
end
"#;

/// What every agent holds, and the last error.
const STATE: &str = "(word log-of-errors map [ t -> [ (list who xcor ycor heading color size turn label) ] of t ] sort turtles map [ p -> [ (list pcolor depth name) ] of p ] sort patches map [ l -> [ (list color thickness) ] of l ] sort links random 1000000)";

fn states(m: &mut Model, rounds: usize) -> Vec<String> {
    m.run("random-seed 11 setup").unwrap();
    let mut found = Vec::new();
    for round in 0..rounds {
        for which in 0..=24 {
            m.run(&format!("try {which}")).unwrap();
            // Every round fully, and between commands now and then.
            if round % 7 == 0 || which == 24 {
                found.push(format!("{round} {which} {:?}", m.report(STATE).unwrap()));
            }
        }
    }
    found
}

fn same_as_the_tree(model: impl Fn(&str) -> Model) {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut tree = model(CODE);
    tree.set_jit(false).unwrap();
    let expected = states(&mut tree, 25);
    let mut m = model(CODE);
    m.set_jit(true).unwrap();
    for pass in 0..3 {
        for (got, want) in states(&mut m, 25).iter().zip(&expected) {
            assert!(got == want, "pass {pass}\n got {got}\nwant {want}");
        }
        jit_wait_idle();
    }
}

#[test]
fn in_a_world_that_wraps() {
    same_as_the_tree(common::blank);
}

#[test]
fn in_a_world_with_edges() {
    same_as_the_tree(|code| {
        let interface = logos_engine_native::Interface {
            globals: Vec::new(),
            plots: Vec::new(),
        };
        let topology = logos_engine_native::Topology::new((-6, 8), (-5, 5), false, false).unwrap();
        Model::new(common::language(), &[code], &interface, topology, 0).unwrap()
    });
}
