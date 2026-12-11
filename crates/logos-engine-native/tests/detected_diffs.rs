//! Error wording and small behavior differences the whole-program fuzz and the long runs found: sequence, agent and TRUE/FALSE type words, `with` conditions, list inputs of turtle-set, the dead agent's breed, scale-color over an empty range, directedness from create-links-with of no turtle.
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
    // scale-flat
    (
        r####"set g3 (list (scale-color red 5 10 10) (scale-color red 10 10 10) (scale-color red 15 10 10) (scale-color red 0 0 0) (scale-color red -3 0 0) (scale-color red 7 3 3) (scale-color red 3 3 3) (scale-color red 100 10 10) (scale-color red 10 0 0) (scale-color lime 5 10 10) (scale-color lime 10 10 10) (scale-color lime 15 10 10) (scale-color lime 0 0 0) (scale-color lime -3 0 0) (scale-color lime 7 3 3) (scale-color lime 3 3 3) (scale-color lime 100 10 10) (scale-color lime 10 0 0) (scale-color gray 5 10 10) (scale-color gray 10 10 10) (scale-color gray 15 10 10) (scale-color gray 0 0 0) (scale-color gray -3 0 0) (scale-color gray 7 3 3) (scale-color gray 3 3 3) (scale-color gray 100 10 10) (scale-color gray 10 0 0) (scale-color white 5 10 10) (scale-color white 10 10 10) (scale-color white 15 10 10))"####,
        r####""####,
        None,
        r####"9|9|[10 10 19.9999 10 10 19.9999 10 19.9999 19.9999 60 60 69.9999 60 60 69.9999 60 69.9999 69.9999 0 0 9.9999 0 0 9.9999 0 9.9999 9.9999 0 0 9.9999]|nobody|turtles"####,
    ),
    // scale-flat2
    (
        r####"set g3 (list (scale-color white 0 0 0) (scale-color white -3 0 0) (scale-color white 7 3 3) (scale-color white 3 3 3) (scale-color white 100 10 10) (scale-color white 10 0 0) (scale-color black 5 10 10) (scale-color black 10 10 10) (scale-color black 15 10 10) (scale-color black 0 0 0) (scale-color black -3 0 0) (scale-color black 7 3 3) (scale-color black 3 3 3) (scale-color black 100 10 10) (scale-color black 10 0 0) (scale-color 5 5 10 10) (scale-color 5 10 10 10) (scale-color 5 15 10 10) (scale-color 5 0 0 0) (scale-color 5 -3 0 0) (scale-color 5 7 3 3) (scale-color 5 3 3 3) (scale-color 5 100 10 10) (scale-color 5 10 0 0) (scale-color 135 5 10 10) (scale-color 135 10 10 10) (scale-color 135 15 10 10) (scale-color 135 0 0 0) (scale-color 135 -3 0 0) (scale-color 135 7 3 3) (scale-color 135 3 3 3) (scale-color 135 100 10 10) (scale-color 135 10 0 0))"####,
        r####""####,
        None,
        r####"9|9|[0 0 9.9999 0 9.9999 9.9999 0 0 9.9999 0 0 9.9999 0 9.9999 9.9999 0 0 9.9999 0 0 9.9999 0 9.9999 9.9999 130 130 139.9999 130 130 139.9999 130 139.9999 139.9999]|nobody|turtles"####,
    ),
    // scale-v
    (
        r####"let z length g3 - 3 set g3 (list (scale-color red 10 z z) (scale-color red z z z) (scale-color red 5 z z))"####,
        r####""####,
        None,
        r####"9|9|[19.9999 10 19.9999]|nobody|turtles"####,
    ),
    // scale-patch
    (
        r####"ask patch 0 0 [ set pcolor scale-color red 10 10 10 ] set g3 [pcolor] of patches with [ pxcor = 0 and pycor = 0 ]"####,
        r####""####,
        None,
        r####"9|9|[10]|nobody|turtles"####,
    ),
    // scale-inv
    (
        r####"set g3 (list scale-color red 5 10 0 scale-color red 11 10 0 scale-color red -1 10 0 scale-color red 5 0 10)"####,
        r####""####,
        None,
        r####"9|9|[15 10 19.9999 15]|nobody|turtles"####,
    ),
    // d-with-then-to
    (
        r####"ask turtle 0 [ create-links-with turtles with [ false ] ] ask turtle 1 [ create-link-to turtle 0 ] set g1 count links"####,
        r####""####,
        Some(r####"LINKS is an undirected breed."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // d-with-then-with
    (
        r####"ask turtle 0 [ create-links-with turtles with [ false ] ] ask turtle 1 [ create-link-with turtle 0 ] set g1 count links"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
    ),
    // d-to-then-to
    (
        r####"ask turtle 0 [ create-links-to turtles with [ false ] ] ask turtle 1 [ create-link-to turtle 0 ] set g1 count links"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
    ),
    // d-to-then-with
    (
        r####"ask turtle 0 [ create-links-to turtles with [ false ] ] ask turtle 1 [ create-link-with turtle 0 ] set g1 count links"####,
        r####""####,
        Some(r####"LINKS is a directed breed."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // d-from-then-to
    (
        r####"ask turtle 0 [ create-links-from turtles with [ false ] ] ask turtle 1 [ create-link-to turtle 0 ] set g1 count links"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
    ),
    // d-from-then-with
    (
        r####"ask turtle 0 [ create-links-from turtles with [ false ] ] ask turtle 1 [ create-link-with turtle 0 ] set g1 count links"####,
        r####""####,
        Some(r####"LINKS is a directed breed."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // d-withnobody-then-to
    (
        r####"ask turtle 0 [ create-links-with no-turtles ] ask turtle 1 [ create-link-to turtle 0 ] set g1 count links"####,
        r####""####,
        Some(r####"LINKS is an undirected breed."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // d-withnobody-then-with
    (
        r####"ask turtle 0 [ create-links-with no-turtles ] ask turtle 1 [ create-link-with turtle 0 ] set g1 count links"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
    ),
    // d-dead-then-to
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask my-links [ die ] ] ask turtle 1 [ create-link-to turtle 0 ] set g1 count links"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
    ),
    // d-dead-then-with
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask my-links [ die ] ] ask turtle 1 [ create-link-with turtle 0 ] set g1 count links"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-0-if_z_[_]
    (
        r####"let z length g3 - 3 if z [ ]"####,
        r####""####,
        Some(r####"IF expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-1-ifelse_z_[_]_[_]
    (
        r####"let z length g3 - 3 ifelse z [ ] [ ]"####,
        r####""####,
        Some(r####"IFELSE expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-2-set_g1_ifelse-value_z_[_1_]_[_
    (
        r####"let z length g3 - 3 set g1 ifelse-value z [ 1 ] [ 2 ]"####,
        r####""####,
        Some(
            r####"IFELSE-VALUE expected input to be a TRUE/FALSE but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-3-while_[_z_]_[_]
    (
        r####"let z length g3 - 3 while [ z ] [ ]"####,
        r####""####,
        Some(r####"WHILE expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-4-set_g1_(z_and_true)
    (
        r####"let z length g3 - 3 set g1 (z and true)"####,
        r####""####,
        Some(r####"AND expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-5-set_g1_(true_and_z)
    (
        r####"let z length g3 - 3 set g1 (true and z)"####,
        r####""####,
        Some(r####"AND expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-6-set_g1_(z_or_true)
    (
        r####"let z length g3 - 3 set g1 (z or true)"####,
        r####""####,
        Some(r####"OR expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-7-set_g1_(false_or_z)
    (
        r####"let z length g3 - 3 set g1 (false or z)"####,
        r####""####,
        Some(r####"OR expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-8-set_g1_not_z
    (
        r####"let z length g3 - 3 set g1 not z"####,
        r####""####,
        Some(r####"NOT expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-9-set_g1_(true_xor_z)
    (
        r####"let z length g3 - 3 set g1 (true xor z)"####,
        r####""####,
        Some(r####"XOR expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-10-set_g1_all?_turtles_[_z_]
    (
        r####"let z length g3 - 3 set g1 all? turtles [ z ]"####,
        r####""####,
        Some(r####"ALL? expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-11-set_g1_any?_turtles_with_[_z_]
    (
        r####"let z length g3 - 3 set g1 any? turtles with [ z ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-12-set_g1_count_turtles_with_[_z_
    (
        r####"let z length g3 - 3 set g1 count turtles with [ z ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-13-set_g1_one-of_turtles_with_[_z
    (
        r####"let z length g3 - 3 set g1 one-of turtles with [ z ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 1), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-14-set_g1_turtles_with_[_z_]
    (
        r####"let z length g3 - 3 set g1 turtles with [ z ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-15-ask_turtles_with_[_z_]_[_]
    (
        r####"let z length g3 - 3 ask turtles with [ z ] [ ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-16-set_g1_max-one-of_turtles_with
    (
        r####"let z length g3 - 3 set g1 max-one-of turtles with [ z ] [ who ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-17-set_g1_patches_with_[_z_]
    (
        r####"let z length g3 - 3 set g1 patches with [ z ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (patch -4 4), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-18-set_g1_filter_[_x_->_z_]_g3
    (
        r####"let z length g3 - 3 set g1 filter [ x -> z ] g3"####,
        r####""####,
        Some(r####"FILTER expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-19-set_g1_turtles_with_[_who_=_0_
    (
        r####"let z length g3 - 3 set g1 turtles with [ who = 0 or z ]"####,
        r####""####,
        Some(r####"OR expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-20-set_g1_turtles_with_[_not_z_]
    (
        r####"let z length g3 - 3 set g1 turtles with [ not z ]"####,
        r####""####,
        Some(r####"NOT expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-21-set_g1_other_turtles_with_[_z_
    (
        r####"let z length g3 - 3 set g1 other turtles with [ z ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-22-set_g1_turtles_with-max_[_z_]
    (
        r####"let z length g3 - 3 set g1 turtles with-max [ z ]"####,
        r####""####,
        None,
        r####"(agentset, 5 turtles)|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-23-set_g1_turtles_with-min_[_who_
    (
        r####"let z length g3 - 3 set g1 turtles with-min [ who ]"####,
        r####""####,
        None,
        r####"(agentset, 1 turtle)|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-24-set_g1_[_who_]_of_turtles_with
    (
        r####"let z length g3 - 3 set g1 [ who ] of turtles with [ z ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-25-ask_turtles_[_if_z_[_]_]
    (
        r####"let z length g3 - 3 ask turtles [ if z [ ] ]"####,
        r####""####,
        Some(r####"IF expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-27-set_g1_min-one-of_turtles_with
    (
        r####"let z length g3 - 3 set g1 min-one-of turtles with [ z ] [ who ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-29-if_(z)_[_]
    (
        r####"let z length g3 - 3 if (z) [ ]"####,
        r####""####,
        Some(r####"IF expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-30-if_(g1)_[_]
    (
        r####"let z length g3 - 3 if (g1) [ ]"####,
        r####""####,
        Some(r####"IF expected input to be a TRUE/FALSE but got the number 9 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-31-set_g1_ifelse-value_(g4)_[_1_]
    (
        r####"let z length g3 - 3 set g1 ifelse-value (g4) [ 1 ] [ 2 ]"####,
        r####""####,
        Some(r####"IFELSE-VALUE expected input to be a TRUE/FALSE but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-33-ifelse_g3_[_]_[_]
    (
        r####"let z length g3 - 3 ifelse g3 [ ] [ ]"####,
        r####""####,
        Some(r####"IFELSE expected input to be a TRUE/FALSE but got the list [1 2 3] instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // b-34-while_[_g3_]_[_]
    (
        r####"let z length g3 - 3 while [ g3 ] [ ]"####,
        r####""####,
        Some(r####"WHILE expected input to be a TRUE/FALSE but got the list [1 2 3] instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-0-empty?_0
    (
        r####"let z length g3 - 3 set g1 empty? z"####,
        r####""####,
        Some(r####"EMPTY? expected input to be a string or list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-1-length_0
    (
        r####"let z length g3 - 3 set g1 length z"####,
        r####""####,
        Some(r####"LENGTH expected input to be a string or list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-2-reverse_0
    (
        r####"let z length g3 - 3 set g1 reverse z"####,
        r####""####,
        Some(
            r####"REVERSE expected input to be a string or list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-3-sublist_0_0_1
    (
        r####"let z length g3 - 3 set g1 sublist z z 1"####,
        r####""####,
        Some(r####"SUBLIST expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-4-first_0
    (
        r####"let z length g3 - 3 set g1 first z"####,
        r####""####,
        Some(r####"FIRST expected input to be a string or list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-5-last_0
    (
        r####"let z length g3 - 3 set g1 last z"####,
        r####""####,
        Some(r####"LAST expected input to be a string or list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-6-but-first_0
    (
        r####"let z length g3 - 3 set g1 but-first z"####,
        r####""####,
        Some(
            r####"BUT-FIRST expected input to be a string or list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-7-but-last_0
    (
        r####"let z length g3 - 3 set g1 but-last z"####,
        r####""####,
        Some(
            r####"BUT-LAST expected input to be a string or list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-8-item_0_0
    (
        r####"let z length g3 - 3 set g1 item z z"####,
        r####""####,
        Some(r####"ITEM expected input to be a string or list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-9-position_1_0
    (
        r####"let z length g3 - 3 set g1 position 1 z"####,
        r####""####,
        Some(
            r####"POSITION expected input to be a string or list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-10-remove-item_0_0
    (
        r####"let z length g3 - 3 set g1 remove-item z z"####,
        r####""####,
        Some(
            r####"REMOVE-ITEM expected input to be a string or list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-11-remove_1_0
    (
        r####"let z length g3 - 3 set g1 remove 1 z"####,
        r####""####,
        Some(r####"REMOVE expected input to be a string or list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-12-member?_1_0
    (
        r####"let z length g3 - 3 set g1 member? 1 z"####,
        r####""####,
        Some(
            r####"MEMBER? expected input to be a string or list or agentset but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-13-fput_1_0
    (
        r####"let z length g3 - 3 set g1 fput 1 z"####,
        r####""####,
        Some(r####"FPUT expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-14-lput_1_0
    (
        r####"let z length g3 - 3 set g1 lput 1 z"####,
        r####""####,
        Some(r####"LPUT expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-15-sort_0
    (
        r####"let z length g3 - 3 set g1 sort z"####,
        r####""####,
        Some(r####"SORT expected input to be a list or agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-16-shuffle_0
    (
        r####"let z length g3 - 3 set g1 shuffle z"####,
        r####""####,
        Some(r####"SHUFFLE expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-17-one-of_0
    (
        r####"let z length g3 - 3 set g1 one-of z"####,
        r####""####,
        Some(
            r####"ONE-OF expected input to be a list or agentset but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-18-n-of_1_0
    (
        r####"let z length g3 - 3 set g1 n-of 1 z"####,
        r####""####,
        Some(r####"N-OF expected input to be a list or agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-20-remove-duplicates_0
    (
        r####"let z length g3 - 3 set g1 remove-duplicates z"####,
        r####""####,
        Some(
            r####"REMOVE-DUPLICATES expected input to be a list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-21-sum_0
    (
        r####"let z length g3 - 3 set g1 sum z"####,
        r####""####,
        Some(r####"SUM expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-22-max_0
    (
        r####"let z length g3 - 3 set g1 max z"####,
        r####""####,
        Some(r####"MAX expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-23-min_0
    (
        r####"let z length g3 - 3 set g1 min z"####,
        r####""####,
        Some(r####"MIN expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-24-mean_0
    (
        r####"let z length g3 - 3 set g1 mean z"####,
        r####""####,
        Some(r####"MEAN expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-25-median_0
    (
        r####"let z length g3 - 3 set g1 median z"####,
        r####""####,
        Some(r####"MEDIAN expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-26-modes_0
    (
        r####"let z length g3 - 3 set g1 modes z"####,
        r####""####,
        Some(r####"MODES expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-27-variance_0
    (
        r####"let z length g3 - 3 set g1 variance z"####,
        r####""####,
        Some(r####"VARIANCE expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-28-standard-deviation_0
    (
        r####"let z length g3 - 3 set g1 standard-deviation z"####,
        r####""####,
        Some(
            r####"STANDARD-DEVIATION expected input to be a list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-29-is-list?_0
    (
        r####"let z length g3 - 3 set g1 is-list? z"####,
        r####""####,
        None,
        r####"false|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-30-(sentence_0_1)
    (
        r####"let z length g3 - 3 set g1 (sentence z 1)"####,
        r####""####,
        None,
        r####"[0 1]|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-31-replace-item_0_0_1
    (
        r####"let z length g3 - 3 set g1 replace-item z z 1"####,
        r####""####,
        Some(
            r####"REPLACE-ITEM expected input to be a string or list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-32-insert-item_0_0_1
    (
        r####"let z length g3 - 3 set g1 insert-item z z 1"####,
        r####""####,
        Some(
            r####"INSERT-ITEM expected input to be a string or list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-33-map_[x_->_x]_0
    (
        r####"let z length g3 - 3 set g1 map [x -> x] z"####,
        r####""####,
        Some(r####"MAP expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-34-filter_[x_->_true]_0
    (
        r####"let z length g3 - 3 set g1 filter [x -> true] z"####,
        r####""####,
        Some(r####"FILTER expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-35-reduce_[[x_y]_->_x]_0
    (
        r####"let z length g3 - 3 set g1 reduce [[x y] -> x] z"####,
        r####""####,
        Some(r####"REDUCE expected input to be a list but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-36-sort-by_[[x_y]_->_x_<_y]
    (
        r####"let z length g3 - 3 set g1 sort-by [[x y] -> x < y] z"####,
        r####""####,
        Some(
            r####"SORT-BY expected input to be a list or agentset but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-38-word_0_1
    (
        r####"let z length g3 - 3 set g1 word z 1"####,
        r####""####,
        None,
        r####"01|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-39-position_"a"_0
    (
        r####"let z length g3 - 3 set g1 position "a" z"####,
        r####""####,
        Some(
            r####"POSITION expected input to be a string or list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-40-substring_0_0_1
    (
        r####"let z length g3 - 3 set g1 substring z z 1"####,
        r####""####,
        Some(r####"SUBSTRING expected input to be a string but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-41-read-from-string_0
    (
        r####"let z length g3 - 3 set g1 read-from-string z"####,
        r####""####,
        Some(
            r####"READ-FROM-STRING expected input to be a string but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-42-is-string?_0
    (
        r####"let z length g3 - 3 set g1 is-string? z"####,
        r####""####,
        None,
        r####"false|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-43-n-values_1_0
    (
        r####"let z length g3 - 3 set g1 n-values 1 z"####,
        r####""####,
        Some(
            r####"N-VALUES expected input to be an anonymous reporter but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-45-list_1_2
    (
        r####"let z length g3 - 3 set g1 list 1 2"####,
        r####""####,
        None,
        r####"[1 2]|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-47-any?_0
    (
        r####"let z length g3 - 3 set g1 any? z"####,
        r####""####,
        Some(r####"ANY? expected input to be an agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-49-count_0
    (
        r####"let z length g3 - 3 set g1 count z"####,
        r####""####,
        Some(r####"COUNT expected input to be an agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-50-empty?_nobody
    (
        r####"let z length g3 - 3 set g1 empty? g4"####,
        r####""####,
        Some(r####"EMPTY? expected input to be a string or list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-51-length_nobody
    (
        r####"let z length g3 - 3 set g1 length g4"####,
        r####""####,
        Some(r####"LENGTH expected input to be a string or list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-52-reverse_nobody
    (
        r####"let z length g3 - 3 set g1 reverse g4"####,
        r####""####,
        Some(r####"REVERSE expected input to be a string or list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-53-empty?_turtles
    (
        r####"let z length g3 - 3 set g1 empty? g5"####,
        r####""####,
        Some(
            r####"EMPTY? expected input to be a string or list but got the agentset turtles instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-54-length_turtles
    (
        r####"let z length g3 - 3 set g1 length g5"####,
        r####""####,
        Some(
            r####"LENGTH expected input to be a string or list but got the agentset turtles instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-55-reverse_turtles
    (
        r####"let z length g3 - 3 set g1 reverse g5"####,
        r####""####,
        Some(
            r####"REVERSE expected input to be a string or list but got the agentset turtles instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-56-first_turtles
    (
        r####"let z length g3 - 3 set g1 first g5"####,
        r####""####,
        Some(
            r####"FIRST expected input to be a string or list but got the agentset turtles instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-57-member?_1_nobody
    (
        r####"let z length g3 - 3 set g1 member? 1 g4"####,
        r####""####,
        Some(
            r####"MEMBER? expected input to be a string or list or agentset but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-58-member?_1_turtles
    (
        r####"let z length g3 - 3 set g1 member? 1 g5"####,
        r####""####,
        Some(r####"MEMBER? expected input to be an agent but got the number 1 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-59-item_0_nobody
    (
        r####"let z length g3 - 3 set g1 item z g4"####,
        r####""####,
        Some(r####"ITEM expected input to be a string or list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-60-one-of_nobody
    (
        r####"let z length g3 - 3 set g1 one-of g4"####,
        r####""####,
        Some(r####"ONE-OF expected input to be a list or agentset but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-61-n-of_1_nobody
    (
        r####"let z length g3 - 3 set g1 n-of 1 g4"####,
        r####""####,
        Some(r####"N-OF expected input to be a list or agentset but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-62-sort_nobody
    (
        r####"let z length g3 - 3 set g1 sort g4"####,
        r####""####,
        Some(r####"SORT expected input to be a list or agentset but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-63-sort_turtles
    (
        r####"let z length g3 - 3 set g1 sort g5"####,
        r####""####,
        None,
        r####"[(turtle 0) (turtle 1) (turtle 2) (turtle 3) (turtle 4)]|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-64-sublist_nobody_0_1
    (
        r####"let z length g3 - 3 set g1 sublist g4 z 1"####,
        r####""####,
        Some(r####"SUBLIST expected input to be a list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-65-substring_nobody_0_1
    (
        r####"let z length g3 - 3 set g1 substring g4 z 1"####,
        r####""####,
        Some(r####"SUBSTRING expected input to be a string but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-66-shuffle_nobody
    (
        r####"let z length g3 - 3 set g1 shuffle g4"####,
        r####""####,
        Some(r####"SHUFFLE expected input to be a list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-67-remove-duplicates_nobody
    (
        r####"let z length g3 - 3 set g1 remove-duplicates g4"####,
        r####""####,
        Some(r####"REMOVE-DUPLICATES expected input to be a list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-68-max_nobody
    (
        r####"let z length g3 - 3 set g1 max g4"####,
        r####""####,
        Some(r####"MAX expected input to be a list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // seq-69-sum_nobody
    (
        r####"let z length g3 - 3 set g1 sum g4"####,
        r####""####,
        Some(r####"SUM expected input to be a list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-1
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ move-to nobody ]"####,
        r####""####,
        Some(r####"MOVE-TO expected input to be an agent but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-3
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ face nobody ]"####,
        r####""####,
        Some(r####"FACE expected input to be an agent but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-6
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ set g1 distance nobody ]"####,
        r####""####,
        Some(r####"DISTANCE expected input to be an agent but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-8
    (
        r####"let z length g3 - 3 let nb g4 set g5 turtle-set nobody"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 0 turtles)"####,
    ),
    // ag-9
    (
        r####"let z length g3 - 3 let nb g4 set g5 turtle-set patch 0 0"####,
        r####""####,
        Some(
            r####"TURTLE-SET expected input to be a turtle agentset or turtle but got the patch (patch 0 0) instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-10
    (
        r####"let z length g3 - 3 let nb g4 set g5 turtle-set (list 1 2)"####,
        r####""####,
        Some(
            r####"List inputs to TURTLE-SET must only contain turtle, turtle agentset, or list elements.  The list [1 2] contained 1 which is NOT a turtle or turtle agentset."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-12
    (
        r####"let z length g3 - 3 let nb g4 set g5 patch-set turtle 0"####,
        r####""####,
        Some(
            r####"PATCH-SET expected input to be a patch agentset or patch but got the turtle (turtle 0) instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-14
    (
        r####"let z length g3 - 3 let nb g4 set g5 link-set turtle 0"####,
        r####""####,
        Some(
            r####"LINK-SET expected input to be a link agentset or link but got the turtle (turtle 0) instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-17
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ create-arrow-to nobody ]"####,
        r####""####,
        Some(r####"CREATE-ARROW-TO expected input to be a turtle but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-20
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ set g1 count turtles in-radius 0 ]"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-22
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ set g1 [who] of nobody ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-31
    (
        r####"let z length g3 - 3 let nb g4 ask nobody [ ]"####,
        r####""####,
        Some(r####"ASK expected input to be an agent or agentset but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-33
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ set g1 [who] of myself ]"####,
        r####""####,
        Some(r####"There is no agent for MYSELF to refer to."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-34
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ ask turtle 99 [ ] ]"####,
        r####""####,
        Some(r####"ASK expected input to be an agent or agentset but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-35
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ set g1 [who] of turtle 99 ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-36
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ hatch 1 [ die ] ] set g1 [who] of turtle 5"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ag-37
    (
        r####"let z length g3 - 3 let nb g4 ask turtle 0 [ create-arrow-to turtle 1 [ die ] ] ask links [ set g1 1 ] set g1 [color] of arrow 0 1"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or link agentset or turtle or link but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-0-foreach_g3_z
    (
        r####"let z length g3 - 3 foreach g3 z"####,
        r####""####,
        Some(
            r####"FOREACH expected input to be an anonymous command but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-1-set_g1_map_z_g3
    (
        r####"let z length g3 - 3 set g1 map z g3"####,
        r####""####,
        Some(
            r####"MAP expected input to be an anonymous reporter but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-2-set_g1_filter_z_g3
    (
        r####"let z length g3 - 3 set g1 filter z g3"####,
        r####""####,
        Some(
            r####"FILTER expected input to be an anonymous reporter but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-3-set_g1_reduce_z_g3
    (
        r####"let z length g3 - 3 set g1 reduce z g3"####,
        r####""####,
        Some(
            r####"REDUCE expected input to be an anonymous reporter but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-4-set_g1_n-values_2_z
    (
        r####"let z length g3 - 3 set g1 n-values 2 z"####,
        r####""####,
        Some(
            r####"N-VALUES expected input to be an anonymous reporter but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-5-set_g1_sort-by_z_g3
    (
        r####"let z length g3 - 3 set g1 sort-by z g3"####,
        r####""####,
        Some(
            r####"SORT-BY expected input to be an anonymous reporter but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-6-run_z
    (
        r####"let z length g3 - 3 run z"####,
        r####""####,
        Some(
            r####"RUN expected input to be a string or anonymous command but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-7-set_g1_runresult_z
    (
        r####"let z length g3 - 3 set g1 runresult z"####,
        r####""####,
        Some(
            r####"RUNRESULT expected input to be a string or anonymous reporter but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-9-if_z_[_]
    (
        r####"let z length g3 - 3 if z [ ]"####,
        r####""####,
        Some(r####"IF expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-10-ifelse_z_[_]_[_]
    (
        r####"let z length g3 - 3 ifelse z [ ] [ ]"####,
        r####""####,
        Some(r####"IFELSE expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-11-while_[_z_]_[_]
    (
        r####"let z length g3 - 3 while [ z ] [ ]"####,
        r####""####,
        Some(r####"WHILE expected input to be a TRUE/FALSE but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-12-repeat_z_[_]
    (
        r####"let z length g3 - 3 repeat z [ ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-13-set_g1_(map_z_g3_g3)
    (
        r####"let z length g3 - 3 set g1 (map z g3 g3)"####,
        r####""####,
        Some(
            r####"MAP expected input to be an anonymous reporter but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-14-(foreach_g3_g3_z)
    (
        r####"let z length g3 - 3 (foreach g3 g3 z)"####,
        r####""####,
        Some(
            r####"FOREACH expected input to be an anonymous command but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-15-set_g1_[_1_]_of_z
    (
        r####"let z length g3 - 3 set g1 [ 1 ] of z"####,
        r####""####,
        Some(r####"OF expected input to be an agent or agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-16-set_g1_turtle-set_z
    (
        r####"let z length g3 - 3 set g1 turtle-set z"####,
        r####""####,
        Some(
            r####"TURTLE-SET expected input to be a turtle agentset or turtle but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-17-set_g1_turtle-set_(list_z)
    (
        r####"let z length g3 - 3 set g1 turtle-set (list z)"####,
        r####""####,
        Some(
            r####"List inputs to TURTLE-SET must only contain turtle, turtle agentset, or list elements.  The list [0] contained 0 which is NOT a turtle or turtle agentset."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-18-set_g1_patch-set_(list_z)
    (
        r####"let z length g3 - 3 set g1 patch-set (list z)"####,
        r####""####,
        Some(
            r####"List inputs to PATCH-SET must only contain patch, patch agentset, or list elements.  The list [0] contained 0 which is NOT a patch or patch agentset."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-19-set_g1_link-set_(list_z)
    (
        r####"let z length g3 - 3 set g1 link-set (list z)"####,
        r####""####,
        Some(
            r####"List inputs to LINK-SET must only contain link, link agentset, or list elements.  The list [0] contained 0 which is NOT a link or link agentset."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-20-set_g1_turtle-set_(list_g5_z)
    (
        r####"let z length g3 - 3 set g1 turtle-set (list g5 z)"####,
        r####""####,
        Some(
            r####"List inputs to TURTLE-SET must only contain turtle, turtle agentset, or list elements.  The list [turtles 0] contained 0 which is NOT a turtle or turtle agentset."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-21-set_g1_turtle-set_(list_(list_
    (
        r####"let z length g3 - 3 set g1 turtle-set (list (list z))"####,
        r####""####,
        Some(
            r####"List inputs to TURTLE-SET must only contain turtle, turtle agentset, or list elements.  The list [0] contained 0 which is NOT a turtle or turtle agentset."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-23-set_g1_n-of_1_z
    (
        r####"let z length g3 - 3 set g1 n-of 1 z"####,
        r####""####,
        Some(r####"N-OF expected input to be a list or agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-24-set_g1_one-of_z
    (
        r####"let z length g3 - 3 set g1 one-of z"####,
        r####""####,
        Some(
            r####"ONE-OF expected input to be a list or agentset but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-25-set_g1_max-one-of_z_[_who_]
    (
        r####"let z length g3 - 3 set g1 max-one-of z [ who ]"####,
        r####""####,
        Some(r####"MAX-ONE-OF expected input to be an agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-26-set_g1_min-n-of_1_z_[_who_]
    (
        r####"let z length g3 - 3 set g1 min-n-of 1 z [ who ]"####,
        r####""####,
        Some(r####"MIN-N-OF expected input to be an agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-27-set_g1_count_z
    (
        r####"let z length g3 - 3 set g1 count z"####,
        r####""####,
        Some(r####"COUNT expected input to be an agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-28-set_g1_any?_z
    (
        r####"let z length g3 - 3 set g1 any? z"####,
        r####""####,
        Some(r####"ANY? expected input to be an agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-29-ask_turtle_0_[_move-to_z_]
    (
        r####"let z length g3 - 3 ask turtle 0 [ move-to z ]"####,
        r####""####,
        Some(r####"MOVE-TO expected input to be an agent but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-30-ask_turtle_0_[_face_z_]
    (
        r####"let z length g3 - 3 ask turtle 0 [ face z ]"####,
        r####""####,
        Some(r####"FACE expected input to be an agent but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-31-ask_turtle_0_[_create-arrow-to
    (
        r####"let z length g3 - 3 ask turtle 0 [ create-arrow-to z ]"####,
        r####""####,
        Some(
            r####"CREATE-ARROW-TO expected input to be a turtle but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-32-ask_turtle_0_[_create-arrows-t
    (
        r####"let z length g3 - 3 ask turtle 0 [ create-arrows-to z ]"####,
        r####""####,
        Some(
            r####"CREATE-ARROWS-TO expected input to be an agentset but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-33-ask_turtle_0_[_create-link-wit
    (
        r####"let z length g3 - 3 ask turtle 0 [ create-link-with z ]"####,
        r####""####,
        Some(
            r####"CREATE-LINK-WITH expected input to be a turtle but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-34-ask_turtle_0_[_set_g1_distance
    (
        r####"let z length g3 - 3 ask turtle 0 [ set g1 distance z ]"####,
        r####""####,
        Some(r####"DISTANCE expected input to be an agent but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-35-set_g1_[_who_]_of_z
    (
        r####"let z length g3 - 3 set g1 [ who ] of z"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-36-set_g1_[_pxcor_]_of_z
    (
        r####"let z length g3 - 3 set g1 [ pxcor ] of z"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or patch agentset or turtle or patch but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-37-set_g1_[_end1_]_of_z
    (
        r####"let z length g3 - 3 set g1 [ end1 ] of z"####,
        r####""####,
        Some(
            r####"OF expected input to be a link agentset or link but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-38-set_g1_[_pcolor_]_of_z
    (
        r####"let z length g3 - 3 set g1 [ pcolor ] of z"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or patch agentset or turtle or patch but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-39-set_g1_[_who_+_1_]_of_z
    (
        r####"let z length g3 - 3 set g1 [ who + 1 ] of z"####,
        r####""####,
        Some(r####"OF expected input to be an agent or agentset but got the number 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-40-ask_z_[_]
    (
        r####"let z length g3 - 3 ask z [ ]"####,
        r####""####,
        Some(
            r####"ASK expected input to be an agent or agentset but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-42-set_g1_turtles_with_[_z_]
    (
        r####"let z length g3 - 3 set g1 turtles with [ z ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-43-set_g1_[_self_]_of_turtles_wit
    (
        r####"let z length g3 - 3 set g1 [ self ] of turtles with [ z ]"####,
        r####""####,
        Some(r####"WITH expected a true/false value from (turtle 0), but got 0 instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-46-set_g1_position_1_z
    (
        r####"let z length g3 - 3 set g1 position 1 z"####,
        r####""####,
        Some(
            r####"POSITION expected input to be a string or list but got the number 0 instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // w2-47-set_g1_one-of_g3_+_z
    (
        r####"let z length g3 - 3 set g1 one-of g3 + z"####,
        r####""####,
        None,
        r####"3|9|[1 2 3]|nobody|turtles"####,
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
