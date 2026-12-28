//! Agents, `nobody`, lists, strings and numbers compared where variables, globals and locals are
//! kept, conditions over the turtles on a patch, and conditions that compare with a variable of
//! `myself`: the same world and the same errors as the tree gives, step by step.

#![cfg(feature = "jit")]

mod common;

use logos_engine_native::Model;

const CODE: &str = r#"globals [ log-of-errors total chosen thing ]
patches-own [ owner value spot ]
turtles-own [ partner other-one tag amount ]
links-own [ kept-by ]
breed [ cats cat ]
breed [ dogs dog ]
to setup
  clear-all
  set chosen nobody
  ask patches [ set owner nobody set value random-float 1 set spot one-of neighbors ]
  create-cats 25 [ setxy random-xcor random-ycor ]
  create-dogs 25 [ setxy random 3 random 2 ]
  ask turtles [
    set partner nobody
    set other-one one-of other turtles
    set tag one-of (list "a" "b" (list 1 who) 4)
  ]
  ask cats [ create-link-with one-of dogs [ set kept-by one-of cats ] ]
  reset-ticks
end
to try [ which ]
  carefully [ attempt which ] [ set log-of-errors (word which ": " error-message) ]
end
to meet
  if partner != nobody [ stop ]
  set partner one-of (other turtles-here with [ partner = nobody ])
  if partner = nobody [ stop ]
  if [ partner ] of partner != nobody [ set partner nobody stop ]
  ask partner [ set partner myself ]
end
to attempt [ which ]
  if which = 0 [ ask turtles [ meet ] ]
  if which = 1 [ ask turtles [ if partner != nobody and random 4 = 0 [ ask partner [ set partner nobody ] set partner nobody ] ] ]
  if which = 2 [ ask turtles [ if nobody = other-one [ set other-one one-of other turtles ] ] ]
  if which = 3 [ ask turtles [ if other-one = partner [ set total total + 1 ] if partner != other-one [ set total total + 0.5 ] ] ]
  if which = 4 [ set chosen one-of turtles ask turtles [ if other-one = chosen [ set color red ] if chosen = nobody [ set color blue ] ] ]
  if which = 5 [ if random 3 = 0 [ ask one-of turtles [ die ] create-dogs 1 [ set partner nobody set other-one self set tag "b" ] ] ]
  if which = 6 [ ask turtles [ let t tag if t = [ tag ] of other-one [ set total total + 1 ] ] ]
  if which = 7 [ ask turtles [ let t other-one ifelse t = nobody [ set amount amount + 1 ] [ if t != partner [ set amount amount + 2 ] ] ] ]
  if which = 8 [ ask turtles [ if tag = amount [ set amount amount + 1 ] if amount = tag [ set amount 4 ] ] ]
  if which = 9 [ ask patches [ if owner = nobody [ set owner one-of turtles-here ] ] ]
  if which = 10 [ ask patches [ if owner != nobody [ set owner one-of (list nobody 3 one-of turtles one-of links self) ] ] ]
  if which = 11 [ ask patches [ if spot = [ spot ] of spot [ set spot one-of neighbors ] if owner = spot [ set pcolor 15 ] ] ]
  if which = 12 [ ask turtles [ if [ partner ] of other-one = self [ rt 10 ] if [ partner ] of other-one = chosen [ lt 5 ] ] ]
  if which = 13 [ ask links [ if kept-by = nobody [ set kept-by one-of cats set color green ] ] ]
  if which = 14 [ ask turtles [ set amount count turtles-here with [ partner = nobody and color != 15 ] ] ]
  if which = 15 [ ask turtles [ if any? other turtles-here with [ tag = [ tag ] of myself ] [ set total total + 1 ] ] ]
  if which = 16 [ ask patches [ set value value + count dogs-here with [ amount > 1 ] + count (turtles-on neighbors) with [ color > 50 ] ] ]
  if which = 17 [ ask patches [ let s turtles-here with [ who mod 2 = 0 ] if any? s [ set pcolor [ color ] of one-of s ] ] ]
  if which = 18 [ ask patches [ if any? turtles-here with [ [ value ] of myself > amount ] [ set value 0 ] ] ]
  if which = 19 [ ask patches [ let above neighbors with [ pycor = [ pycor ] of myself + 1 ] set value precision (mean [ value ] of above + 0.1) 16 if value > 1 [ set value value - 1 ] ] ]
  if which = 20 [ ask patches [ set total total + count neighbors4 with [ value < [ value ] of myself ] ] ]
  if which = 21 [ ask patches [ set total total + count neighbors with [ owner = [ owner ] of myself ] ] ]
  if which = 22 [ ask turtles [ set total total + count turtles with [ amount > [ amount ] of myself ] ] ]
  if which = 23 [ ask turtles [ set total total + count turtles with [ amount > [ tag ] of myself ] ] ]
  if which = 24 [ ask patches with [ pxcor = 0 ] [ set value -0.0001 * value set value precision value 5 set value precision (value / 3) 17 ] ]
  if which = 25 [ ask turtles [ setxy random 3 random 2 ] ]
  if which = 26 [ ask turtles [ let few turtles-here with [ who < 9 ] set total total + count few with [ amount > 1 ] if any? few with [ tag = "a" ] [ rt 1 ] ] ]
  if which = 27 [ ask turtles [ if any? turtles-here with [ tag > 3 ] [ rt 1 ] ] ]
  if which = 28 [ ask turtles [ ifelse random 2 = 0 [ set amount tag ] [ set tag amount ] ] ]
  if which = 29 [ ask turtles [ setxy random-xcor random-ycor set amount who mod 5 set tag one-of (list "a" "b" (list 1 who) 4) ] ]
  if which = 31 [ ask turtles [ rt random 90 if heading < towardsxy (pxcor + 0.5) (pycor + 0.5) [ set total total + 1 ] if heading >= towardsxy (pxcor - 0.5) amount [ set total total + 2 ] ] ]
  if which = 32 [ ask patches [ if value * 360 > towardsxy (pxcor + 0.5) pycor [ set total total + 1 ] if 90 <= towardsxy (pxcor + 0.5) pycor [ set total total + 2 ] ] ]
  if which = 33 [ ask turtles [ if heading < towardsxy pxcor amount [ set total total + 1 ] ] ]
  if which = 34 [ ask turtles [ set thing one-of [ link-neighbors ] of other-one if thing != nobody [ set other-one thing ] ] ]
  if which = 35 [ ask turtles [ set thing one-of [ link-neighbors ] of one-of (list self partner chosen patch-here turtles-here) ] ]
  if which = 36 [ ask turtles [ let near turtles-here if random 5 = 0 [ ask one-of near [ die ] ] set thing one-of near ] create-dogs 3 [ set partner nobody ] ]
  if which = 37 [ ask cats [ create-links-with n-of 2 other cats [ set kept-by nobody ] ] ask cats [ set thing one-of link-neighbors ] ask n-of 5 links [ die ] ]
  if which = 38 [ ask turtles [ set thing sum [ amount ] of turtles-here set total total + thing + (sum [ value ] of neighbors4) + (sum [ xcor ] of cats) + sum [ amount ] of turtles-on neighbors ] ]
  if which = 39 [ ask patches [ set thing mean [ value ] of neighbors ] set thing mean [ amount ] of cats set thing mean [ value ] of patches with [ pxcor > 2 ] ]
  if which = 40 [ ask patches [ set thing mean [ amount ] of turtles-here ] ]
  if which = 41 [ ask turtles [ set thing sum [ tag ] of turtles-on neighbors set thing mean [ tag ] of turtles with [ tag = "a" or is-list? tag ] ] ]
  if which = 42 [ ask turtles [ set thing sum [ amount ] of one-of (list self chosen turtles-here) ] ]
  if which = 43 [ ask turtles [ if distance other-one < 3 [ set total total + 1 ] let t other-one set amount distance t set amount amount + 0.5 * sqrt distance t ] ]
  if which = 44 [ ask patches [ set value distance spot / 10 ask turtles-here [ if distance myself > 0.4 [ set total total + 1 ] ] if distance owner < 2 [ set pcolor 25 ] ] ]
  if which = 45 [ ask turtles [ if chosen != nobody [ set amount distance chosen ] ] ask turtles [ set amount distance myself ] ]
  if which = 46 [ clear-patches ask patches [ set owner nobody set spot one-of neighbors if random 9 = 0 [ set plabel pxcor set plabel-color red ] ] set total total + (count patches with [ plabel != "" ]) + sum [ plabel-color ] of patches ]
  if which = 30 [ ask turtles [ set total total + count turtles with [ self > myself ] + count cats with [ myself <= self and amount > 1 ] ] tick ]
end
"#;

/// What every agent holds, and the last error.
const STATE: &str = "(word log-of-errors total chosen thing \
    map [ t -> [ (list who xcor ycor heading color partner other-one tag amount) ] of t ] sort turtles \
    map [ l -> [ (list color kept-by) ] of l ] sort links \
    map [ p -> [ (list pcolor owner value spot) ] of p ] sort patches random 1000000)";

fn states(m: &mut Model, rounds: usize) -> Vec<String> {
    m.run("random-seed 11 setup").unwrap();
    let mut found = Vec::new();
    for round in 0..rounds {
        for which in 0..=46 {
            m.run(&format!("try {which}")).unwrap();
            if round % 7 == 0 || which == 46 {
                found.push(format!("{round} {which} {:?}", m.report(STATE).unwrap()));
            }
        }
    }
    found
}

#[test]
fn values_compared_where_they_are_kept_compare_as_the_tree_compares_them() {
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
