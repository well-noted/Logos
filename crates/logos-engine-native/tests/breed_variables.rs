//! Breeds' own variables, in procedures that have become machine code: names several breeds
//! declare in different places, and names a breed doesn't have.
//! The same world and the same errors as the tree gives, step by step.

#![cfg(feature = "jit")]

mod common;

use logos_engine_native::Model;

const CODE: &str = r#"breed [ cats cat ]
breed [ dogs dog ]
breed [ birds bird ]
directed-link-breed [ roads road ]
undirected-link-breed [ bonds bond ]
globals [ log-of-errors total ]
turtles-own [ weight ]
links-own [ pull load ]
cats-own [ age name friend tame? ]
dogs-own [ fur tame? age friend ]
birds-own [ span name ]
roads-own [ kind since ]
bonds-own [ since tight? ]
to setup
  clear-all
  create-cats 5 [ set age who set name "cat" set friend self ]
  create-dogs 5 [ set age 3 * who set fur 0.5 set friend self ]
  create-birds 4 [ set span 2 set name who ]
  create-turtles 2
  ask turtles [ setxy random-xcor random-ycor set weight 10 + who ]
  ask cats [ set friend one-of dogs set tame? who > 2 create-roads-to dogs [ set kind 1 set since 5 ] ]
  ask dogs [ set friend one-of cats set tame? false create-bonds-with birds [ set since 7 set tight? false ] ]
  ask links [ set pull 100 + [who] of end1 set load 1 ]
  reset-ticks
end
to try [ which ]
  carefully [ attempt which ] [ set log-of-errors (word which ": " error-message) ]
end
to attempt [ which ]
  if which = 0 [ ask cats [ set age age + 1 + weight ] ask dogs [ set age age + 0.5 * weight ] ]
  if which = 1 [ ask turtles [ if breed != birds and breed != turtles [ set age age * 0.75 fd age / 100 ] ] ]
  if which = 2 [ ask turtles [ set weight weight + 1 if weight > 60 [ set weight weight - 50 ] ] ]
  if which = 3 [ ask links [ set pull pull + load if pull > 160 [ set pull 100 set color color + load ] ] ]
  if which = 4 [ ask roads [ set since since + kind set kind kind * -1 ] ask bonds [ set since since + 2 ] ]
  if which = 5 [ ask links [ set since since + 0.25 if since > 40 [ set since 0 ] ] ]
  if which = 6 [ ask dogs [ if [age] of friend > age [ rt [age] of friend set total total + 1 ] ] ]
  if which = 7 [ ask turtles [ set total total + age ] ]
  if which = 8 [ ask turtles [ set span span + 1 ] ]
  if which = 9 [ ask links [ set kind kind + 1 ] ]
  if which = 10 [ ask birds [ set total total + name set name name + 0.5 ] ]
  if which = 11 [ ask cats [ set total total + name ] ]
  if which = 12 [ ask dogs [ if tame? [ set color red ] set tame? not tame? ] ask cats [ if not tame? [ set color blue ] ] ]
  if which = 13 [ ask bonds [ if tight? [ set color green ] set tight? since > 20 ] ]
  if which = 14 [ ask one-of cats [ set breed dogs ] ask one-of dogs [ set breed cats set age 4 set name "new" set tame? true ] ]
  if which = 15 [ ask turtles [ if tame? [ set total total + 1 ] ] ]
  if which = 16 [ ask turtles [ set xcor max-pxcor / 2 - (who mod world-width) / 4 if ycor > max-pycor - 3 [ set ycor min-pycor + 1 ] ] ]
  if which = 17 [ ask cats [ set friend one-of dogs ] ask dogs [ set friend one-of cats ] ]
  if which = 18 [ set total total + sum [age] of cats + sum [age] of (turtle-set cats dogs) + length [span] of birds ]
  if which = 19 [ set total total + sum [age] of turtles with [ who > 2 ] ]
  if which = 20 [ ask patches [ if pxcor > max-pxcor - 2 or pycor * 2 < 0 - world-height + 4 [ set pcolor pcolor + 1 ] ] ]
end
"#;

/// What every agent holds, and the last error.
const STATE: &str = "(word log-of-errors total \
    map [ t -> [ (list who breed xcor ycor heading color weight) ] of t ] sort turtles \
    map [ t -> [ (list age name friend tame?) ] of t ] sort cats \
    map [ t -> [ (list fur tame? age friend) ] of t ] sort dogs \
    map [ t -> [ (list span name) ] of t ] sort birds \
    map [ l -> [ (list color pull load) ] of l ] sort links \
    map [ l -> [ (list kind since) ] of l ] sort roads \
    map [ l -> [ (list since tight?) ] of l ] sort bonds \
    map [ p -> [ pcolor ] of p ] sort patches random 1000000)";

fn states(m: &mut Model, rounds: usize) -> Vec<String> {
    m.run("random-seed 5 setup").unwrap();
    let mut found = Vec::new();
    for round in 0..rounds {
        for which in 0..=20 {
            m.run(&format!("try {which}")).unwrap();
            // Every round fully, and between commands now and then.
            if round % 7 == 0 || which == 20 {
                found.push(format!("{round} {which} {:?}", m.report(STATE).unwrap()));
            }
        }
    }
    found
}

#[test]
fn breeds_variables_are_as_the_tree_has_them() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut tree = common::blank(CODE);
    tree.set_jit(false).unwrap();
    let expected = states(&mut tree, 25);
    let mut m = common::blank(CODE);
    m.set_jit(true).unwrap();
    for pass in 0..3 {
        for (got, want) in states(&mut m, 25).iter().zip(&expected) {
            assert!(got == want, "pass {pass}\n got {got}\nwant {want}");
        }
        jit_wait_idle();
    }
}
