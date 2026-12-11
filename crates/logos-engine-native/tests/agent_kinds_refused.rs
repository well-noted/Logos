//! Who a block of commands or a reporter is for, when the agents asked are of a kind the compiler
//! can't tell (`ask myself`, `[ ... ] of myself`, a global holding an agentset, an anonymous
//! procedure): the agent is refused, as NetLogo does, statement by statement for commands and
//! before anything runs for a reporter; variables read alone say it in their own words; `create-
//! links-with` of an empty block draws no second shuffle; `up-to-n-of` of `nobody`; `with-max` and
//! the like take only numbers; a link given where a turtle or a patch is wanted.
//! Every answer is NetLogo 7.0.4's (an error is the message, or None), so no NetLogo is needed
//! here. Each case is a
//! body for `main` and the procedures it calls, run as `random-seed 42 setup N` (N turtles, as each
//! case says) then `main` in a world of radius 4; then the globals `g1` to `g5` as the run left
//! them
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
    // tp-0
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [a] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-1
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [a + 1] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-2
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [xcor] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-3
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [xcor + 1] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-4
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [who] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-5
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [pxcor] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-6
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [pxcor + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-7
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [p] of myself ] ]"####,
        r####""####,
        None,
        r####"3|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-8
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [p + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"3|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-9
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [w] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a link variable without specifying which link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-10
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [w + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-11
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [color] of myself ] ]"####,
        r####""####,
        Some(
            r####"A patch can't access a turtle or link variable without specifying which agent."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-12
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [color + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-13
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [end1] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a link variable without specifying which link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-14
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [count turtles] of myself ] ]"####,
        r####""####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-15
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [random 2 + a] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-16
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [random 2 + p] of myself ] ]"####,
        r####""####,
        None,
        r####"4|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-17
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [(list a)] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-18
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [a] of myself + 1 ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-19
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 ifelse-value (myself != nobody) [ [(a + size)] of myself ] [ -1 ] ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-20
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [heading] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-21
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [size] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-22
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [breed] of myself ] ]"####,
        r####""####,
        Some(
            r####"A patch can't access a turtle or link variable without specifying which agent."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-23
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [label] of myself ] ]"####,
        r####""####,
        Some(
            r####"A patch can't access a turtle or link variable without specifying which agent."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-24
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [pcolor] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-25
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [pcolor + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-26
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [self] of myself ] ]"####,
        r####""####,
        None,
        r####"(patch 0 0)|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-27
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [distance myself] of myself ] ]"####,
        r####""####,
        None,
        r####"3.770372534146429|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-28
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [link-length] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tp-29
    (
        r####"ask patch 0 0 [ ask turtle 0 [ set g1 [(word a b)] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-0
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [a] of myself ] ]"####,
        r####""####,
        None,
        r####"7|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-1
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [a + 1] of myself ] ]"####,
        r####""####,
        None,
        r####"8|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-2
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [xcor] of myself ] ]"####,
        r####""####,
        None,
        r####"-2.3028702365430096|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-3
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [xcor + 1] of myself ] ]"####,
        r####""####,
        None,
        r####"-1.3028702365430096|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-4
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [who] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-5
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [pxcor] of myself ] ]"####,
        r####""####,
        None,
        r####"-2|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-6
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [pxcor + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"-2|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-7
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [p] of myself ] ]"####,
        r####""####,
        None,
        r####"7|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-8
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [p + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"7|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-9
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [w] of myself ] ]"####,
        r####""####,
        Some(r####"A turtle can't access a link variable without specifying which link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-10
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [w + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-11
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [color] of myself ] ]"####,
        r####""####,
        None,
        r####"95|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-12
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [color + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"95|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-13
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [end1] of myself ] ]"####,
        r####""####,
        Some(r####"A turtle can't access a link variable without specifying which link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-14
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [count turtles] of myself ] ]"####,
        r####""####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-15
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [random 2 + a] of myself ] ]"####,
        r####""####,
        None,
        r####"8|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-16
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [random 2 + p] of myself ] ]"####,
        r####""####,
        None,
        r####"8|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-17
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [(list a)] of myself ] ]"####,
        r####""####,
        None,
        r####"[7]|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-18
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [a] of myself + 1 ] ]"####,
        r####""####,
        None,
        r####"8|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-19
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 ifelse-value (myself != nobody) [ [(a + size)] of myself ] [ -1 ] ] ]"####,
        r####""####,
        None,
        r####"8|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-20
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [heading] of myself ] ]"####,
        r####""####,
        None,
        r####"148|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-21
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [size] of myself ] ]"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-22
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [breed] of myself ] ]"####,
        r####""####,
        None,
        r####"turtles|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-23
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [label] of myself ] ]"####,
        r####""####,
        None,
        r####"|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-24
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [pcolor] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-25
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [pcolor + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-26
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [self] of myself ] ]"####,
        r####""####,
        None,
        r####"(turtle 0)|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-27
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [distance myself] of myself ] ]"####,
        r####""####,
        None,
        r####"3.770372534146429|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-28
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [link-length] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pt-29
    (
        r####"ask turtle 0 [ ask patch 0 0 [ set g1 [(word a b)] of myself ] ]"####,
        r####""####,
        None,
        r####"74|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-0
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [a] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-1
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [a + 1] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-2
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [xcor] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-3
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [xcor + 1] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-4
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [who] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-5
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [pxcor] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a patch variable without specifying which patch"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-6
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [pxcor + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-7
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [p] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a patch variable without specifying which patch"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-8
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [p + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-9
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [w] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-10
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [w + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-11
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [color] of myself ] ]"####,
        r####""####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-12
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [color + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-13
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [end1] of myself ] ]"####,
        r####""####,
        None,
        r####"(turtle 0)|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-14
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [count turtles] of myself ] ]"####,
        r####""####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-15
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [random 2 + a] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-16
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [random 2 + p] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-17
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [(list a)] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-18
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [a] of myself + 1 ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-19
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 ifelse-value (myself != nobody) [ [(a + size)] of myself ] [ -1 ] ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-20
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [heading] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-21
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [size] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-22
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [breed] of myself ] ]"####,
        r####""####,
        None,
        r####"links|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-23
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [label] of myself ] ]"####,
        r####""####,
        None,
        r####"|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-24
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [pcolor] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a patch variable without specifying which patch"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-25
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [pcolor + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-26
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [self] of myself ] ]"####,
        r####""####,
        None,
        r####"(link 0 1)|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-27
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [distance myself] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-28
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [link-length] of myself ] ]"####,
        r####""####,
        None,
        r####"4.458052110442574|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // tl-29
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 0 [ set g1 [(word a b)] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-0
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [a] of myself ] ]"####,
        r####""####,
        None,
        r####"7|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-1
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [a + 1] of myself ] ]"####,
        r####""####,
        None,
        r####"8|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-2
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [xcor] of myself ] ]"####,
        r####""####,
        None,
        r####"-2.3028702365430096|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-3
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [xcor + 1] of myself ] ]"####,
        r####""####,
        None,
        r####"-1.3028702365430096|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-4
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [who] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-5
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [pxcor] of myself ] ]"####,
        r####""####,
        None,
        r####"-2|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-6
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [pxcor + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"-2|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-7
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [p] of myself ] ]"####,
        r####""####,
        None,
        r####"7|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-8
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [p + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"7|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-9
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [w] of myself ] ]"####,
        r####""####,
        Some(r####"A turtle can't access a link variable without specifying which link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-10
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [w + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-11
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [color] of myself ] ]"####,
        r####""####,
        None,
        r####"95|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-12
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [color + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"95|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-13
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [end1] of myself ] ]"####,
        r####""####,
        Some(r####"A turtle can't access a link variable without specifying which link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-14
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [count turtles] of myself ] ]"####,
        r####""####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-15
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [random 2 + a] of myself ] ]"####,
        r####""####,
        None,
        r####"8|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-16
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [random 2 + p] of myself ] ]"####,
        r####""####,
        None,
        r####"8|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-17
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [(list a)] of myself ] ]"####,
        r####""####,
        None,
        r####"[7]|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-18
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [a] of myself + 1 ] ]"####,
        r####""####,
        None,
        r####"8|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-19
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 ifelse-value (myself != nobody) [ [(a + size)] of myself ] [ -1 ] ] ]"####,
        r####""####,
        None,
        r####"8|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-20
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [heading] of myself ] ]"####,
        r####""####,
        None,
        r####"148|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-21
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [size] of myself ] ]"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-22
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [breed] of myself ] ]"####,
        r####""####,
        None,
        r####"turtles|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-23
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [label] of myself ] ]"####,
        r####""####,
        None,
        r####"|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-24
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [pcolor] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-25
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [pcolor + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-26
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [self] of myself ] ]"####,
        r####""####,
        None,
        r####"(turtle 0)|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-27
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [distance myself] of myself ] ]"####,
        r####""####,
        Some(r####"Expected a turtle or a patch but got a link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-28
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [link-length] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lt-29
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 0 [ ask link 0 1 [ set g1 [(word a b)] of myself ] ]"####,
        r####""####,
        None,
        r####"74|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-0
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [a] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-1
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [a + 1] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-2
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [xcor] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-3
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [xcor + 1] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-4
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [who] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-5
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [pxcor] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a patch variable without specifying which patch"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-6
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [pxcor + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-7
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [p] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a patch variable without specifying which patch"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-8
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [p + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-9
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [w] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-10
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [w + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-11
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [color] of myself ] ]"####,
        r####""####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-12
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [color + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-13
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [end1] of myself ] ]"####,
        r####""####,
        None,
        r####"(turtle 0)|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-14
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [count turtles] of myself ] ]"####,
        r####""####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-15
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [random 2 + a] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-16
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [random 2 + p] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-17
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [(list a)] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-18
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [a] of myself + 1 ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-19
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 ifelse-value (myself != nobody) [ [(a + size)] of myself ] [ -1 ] ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-20
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [heading] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-21
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [size] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a turtle variable without specifying which turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-22
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [breed] of myself ] ]"####,
        r####""####,
        None,
        r####"links|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-23
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [label] of myself ] ]"####,
        r####""####,
        None,
        r####"|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-24
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [pcolor] of myself ] ]"####,
        r####""####,
        Some(r####"a link can't access a patch variable without specifying which patch"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-25
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [pcolor + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-26
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [self] of myself ] ]"####,
        r####""####,
        None,
        r####"(link 0 1)|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-27
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [distance myself] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-28
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [link-length] of myself ] ]"####,
        r####""####,
        None,
        r####"4.458052110442574|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // pl-29
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch 0 0 [ set g1 [(word a b)] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-0
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [a] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-1
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [a + 1] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-2
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [xcor] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-3
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [xcor + 1] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-4
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [who] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-5
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [pxcor] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-6
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [pxcor + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-7
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [p] of myself ] ]"####,
        r####""####,
        None,
        r####"3|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-8
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [p + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"3|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-9
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [w] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a link variable without specifying which link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-10
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [w + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-11
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [color] of myself ] ]"####,
        r####""####,
        Some(
            r####"A patch can't access a turtle or link variable without specifying which agent."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-12
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [color + 0] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-13
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [end1] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a link variable without specifying which link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-14
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [count turtles] of myself ] ]"####,
        r####""####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-15
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [random 2 + a] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-16
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [random 2 + p] of myself ] ]"####,
        r####""####,
        None,
        r####"4|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-17
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [(list a)] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-18
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [a] of myself + 1 ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-19
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 ifelse-value (myself != nobody) [ [(a + size)] of myself ] [ -1 ] ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-20
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [heading] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-21
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [size] of myself ] ]"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-22
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [breed] of myself ] ]"####,
        r####""####,
        Some(
            r####"A patch can't access a turtle or link variable without specifying which agent."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-23
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [label] of myself ] ]"####,
        r####""####,
        Some(
            r####"A patch can't access a turtle or link variable without specifying which agent."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-24
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [pcolor] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-25
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [pcolor + 0] of myself ] ]"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-26
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [self] of myself ] ]"####,
        r####""####,
        None,
        r####"(patch 0 0)|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-27
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [distance myself] of myself ] ]"####,
        r####""####,
        Some(r####"Expected a turtle or a patch but got a link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-28
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [link-length] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // lp-29
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask patch 0 0 [ ask link 0 1 [ set g1 [(word a b)] of myself ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // set-patches-fd
    (
        r####"set g5 patches ask g5 [ fd 1 ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|patches"####,
        5,
    ),
    // set-empty-patches-fd
    (
        r####"set g5 patches with [ false ] ask g5 [ fd 1 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|(agentset, 0 patches)"####,
        5,
    ),
    // set-patches-var
    (
        r####"set g5 patches ask g5 [ set g1 xcor ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|patches"####,
        5,
    ),
    // set-patches-var-first
    (
        r####"set g5 patches ask g5 [ set g2 g2 + 1 set g1 xcor ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|10|[1 2 3]|nobody|patches"####,
        5,
    ),
    // set-links-fd
    (
        r####"set g5 links ask g5 [ fd 1 ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|links"####,
        5,
    ),
    // set-turtles-pcolor
    (
        r####"set g5 turtles ask g5 [ set g1 pxcor ]"####,
        r####""####,
        None,
        r####"-1|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // set-patches-of
    (
        r####"set g5 patches set g1 [xcor + 1] of g5"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|patches"####,
        5,
    ),
    // set-patches-of-var
    (
        r####"set g5 patches set g1 [xcor] of g5"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|patches"####,
        5,
    ),
    // set-patches-of-empty
    (
        r####"set g5 patches with [ false ] set g1 [xcor + 1] of g5"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|(agentset, 0 patches)"####,
        5,
    ),
    // ask-turtle-fd-first
    (
        r####"ask patch 0 0 [ set g2 7 fd 1 ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-turtle-fd-last
    (
        r####"ask patch 0 0 [ fd 1 set g2 7 ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-nested-ok
    (
        r####"ask patch 0 0 [ set g2 7 ask turtle 0 [ fd 1 ] ]"####,
        r####""####,
        None,
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // of-single-turtle-p
    (
        r####"set g1 [pxcor + 0] of turtle 0"####,
        r####""####,
        None,
        r####"-2|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // of-single-patch-var-t
    (
        r####"set g1 [xcor] of patch 0 0"####,
        r####""####,
        Some(r####"A patch can't access a turtle variable without specifying which turtle."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // of-single-patch-expr
    (
        r####"set g1 [xcor + 0] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // of-in-of
    (
        r####"set g1 [[xcor + 0] of turtle 0] of patch 0 0"####,
        r####""####,
        None,
        r####"-2.3028702365430096|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // of-in-of2
    (
        r####"set g1 [[pxcor + 0] of turtle 0] of patch 0 0"####,
        r####""####,
        None,
        r####"-2|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-if
    (
        r####"ask patch 0 0 [ if true [ fd 1 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-ifelse-patch-turtle
    (
        r####"ask patch 0 0 [ ifelse true [ set g2 1 ] [ fd 1 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-foreach
    (
        r####"ask patch 0 0 [ foreach [1] [ x -> fd 1 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-foreach-set
    (
        r####"ask patch 0 0 [ foreach [1] [ x -> set g2 xcor ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-let
    (
        r####"ask patch 0 0 [ let z xcor ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-lambda-mixed
    (
        r####"ask patch 0 0 [ run [ -> fd 1 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-with-turtles
    (
        r####"ask patch 0 0 [ set g1 count turtles with [ xcor > 0 ] ]"####,
        r####""####,
        None,
        r####"2|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-sprout
    (
        r####"ask patch 0 0 [ sprout 1 [ fd 1 ] ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-patch-here
    (
        r####"ask patch 0 0 [ set g1 patch-here ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-patch-here-t
    (
        r####"ask turtle 0 [ set g1 patch-here ]"####,
        r####""####,
        None,
        r####"(patch -2 -3)|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-patch-ph
    (
        r####"ask patch 0 0 [ ask patch-here [ ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-link-patch-here
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask patch-here [ ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-end1
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask turtle 2 [ ask end1 [ ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-link-end1
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask end1 [ ] ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-turtle-end1
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 2 [ ask turtle 3 [ set g1 end1 ] ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // ask-patch-empty-of-blk
    (
        r####"ask patch 0 0 [ ]"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s1
    (
        r####"ask patch 0 0 [ set g2 7 fd 1 ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s2
    (
        r####"ask patch 0 0 [ set g2 7 if false [ fd 1 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s3
    (
        r####"ask patch 0 0 [ set g2 7 set g1 random 100 + xcor ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s3b
    (
        r####"ask patch 0 0 [ set g2 7 set g1 random 100 + random 100 + xcor ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s4
    (
        r####"ask patch 0 0 [ foreach [1 2] [ x -> set g2 7 ] fd 1 ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s5
    (
        r####"ask patch 0 0 [ ifelse false [ set g2 1 ] [ set g2 xcor ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s6
    (
        r####"ask patch 0 0 [ set g2 7 repeat 2 [ set g2 g2 + 1 fd 1 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s7
    (
        r####"ask patch 0 0 [ let z 5 set g2 z + xcor ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s8
    (
        r####"ask patch 0 0 [ set g2 7 if (random 10 > 100) or (xcor > 0) [ ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s9
    (
        r####"ask patch 0 0 [ set g2 7 while [ random 10 > 100 ] [ fd 1 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s10
    (
        r####"ask patch 0 0 [ set g2 7 ifelse true [ set g1 1 ] [ ask turtle 0 [ fd 1 ] ] ]"####,
        r####""####,
        None,
        r####"1|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s11
    (
        r####"ask patch 0 0 [ set g2 7 ask turtle 0 [ fd 1 ] ]"####,
        r####""####,
        None,
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s12
    (
        r####"ask patch 0 0 [ set g2 7 ask turtle 0 [ fd 1 ] set g2 8 ]"####,
        r####""####,
        None,
        r####"9|8|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s13
    (
        r####"ask patch 0 0 [ set g2 7 carefully [ fd 1 ] [ set g2 9 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s14
    (
        r####"ask patch 0 0 [ set g2 7 run [ -> set g1 1 ] ]"####,
        r####""####,
        None,
        r####"1|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s15
    (
        r####"ask patch 0 0 [ set g2 7 set g1 count turtles with [ xcor > 0 ] ]"####,
        r####""####,
        None,
        r####"2|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s16
    (
        r####"ask patch 0 0 [ set g2 7 set g1 [xcor] of turtle 0 ]"####,
        r####""####,
        None,
        r####"-2.3028702365430096|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s17
    (
        r####"ask patch 0 0 [ set g2 7 set g1 random 5 if xcor > 0 [ set g2 3 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"4|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s18
    (
        r####"ask patch 0 0 [ set g2 7 print random 5 print xcor ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s19
    (
        r####"ask patch 0 0 [ set g2 7 foreach [1 2] [ x -> set g1 random 5 + xcor ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // s20
    (
        r####"ask patch 0 0 [ set g2 7 foreach [1 2] [ x -> set g1 random 5 ] fd 1 ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"0|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // o1
    (
        r####"set g1 [random 100 + a] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // o2
    (
        r####"set g1 [random 100 + random 100 + a] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // o3
    (
        r####"set g1 [ifelse-value (random 2 = 0) [ a ] [ 1 ]] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // o4
    (
        r####"set g1 [ifelse-value false [ a ] [ 1 ]] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // o5
    (
        r####"set g1 [(random 100) * (xcor + 1)] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // o6
    (
        r####"set g1 [(xcor + 1) * (random 100)] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // o7
    (
        r####"set g1 [(list (random 100) xcor)] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // o8
    (
        r####"set g1 [(list xcor (random 100))] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // o9
    (
        r####"set g1 [(list (random 100) (random 100) (xcor + 1))] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // o10
    (
        r####"set g1 [(list (random 100) (xcor + 1) (random 100))] of patch 0 0"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // L1
    (
        r####"ask patch 0 0 [ set g2 7 foreach [] [ x -> set g1 xcor ] ]"####,
        r####""####,
        None,
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // L2
    (
        r####"ask patch 0 0 [ set g2 7 foreach [1] [ x -> set g1 xcor ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // L3
    (
        r####"set g1 5 ask patch 0 0 [ set g2 7 foreach [1] [ x -> set g1 9 set g1 xcor ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // L5
    (
        r####"set g1 5 ask patch 0 0 [ set g2 7 run [ -> set g1 4 set g1 xcor ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"4|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // L6
    (
        r####"set g1 5 ask patch 0 0 [ set g2 7 set g3 map [ x -> xcor ] [] ]"####,
        r####""####,
        None,
        r####"5|7|[]|nobody|turtles"####,
        5,
    ),
    // L7
    (
        r####"set g1 5 ask patch 0 0 [ set g2 7 set g3 map [ x -> xcor ] [ 1 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"5|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // L8
    (
        r####"let f [ x -> xcor ] ask patch 0 0 [ set g2 7 set g3 map f [ 1 ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"9|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // L9
    (
        r####"let f [ -> set g1 3 set g1 xcor ] ask patch 0 0 [ set g2 7 run f ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"3|7|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // L10
    (
        r####"set g1 5 let f [ x -> set g1 4 set g1 xcor ] foreach [1] f"####,
        r####""####,
        Some(r####"this code can't be run by the observer, only by a turtle"####),
        r####"4|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // L11
    (
        r####"set g1 5 let f [ x -> set g1 4 set g1 xcor ] ask patch 0 0 [ foreach [1] f ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by a turtle"####),
        r####"4|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // L12
    (
        r####"let f [ x -> xcor ] set g3 map f [ 1 ]"####,
        r####""####,
        Some(r####"this code can't be run by the observer, only by a turtle"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // links-empty-block-2
    (
        r####"ask turtle 0 [ create-links-with (n-of 2 (other turtles)) [ ] ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|20125|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // links-block-2
    (
        r####"ask turtle 0 [ create-links-with (n-of 2 (other turtles)) [ set w 1 ] ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|814050|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // links-noblock-2
    (
        r####"ask turtle 0 [ create-links-with (n-of 2 (other turtles)) ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|20125|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // arrows-to-empty-2
    (
        r####"ask turtle 0 [ create-arrows-to (n-of 2 (other turtles)) [ ] ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|20125|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // links-empty-block-3
    (
        r####"ask turtle 0 [ create-links-with (n-of 3 (other turtles)) [ ] ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|996681|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // links-block-3
    (
        r####"ask turtle 0 [ create-links-with (n-of 3 (other turtles)) [ set w 1 ] ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|109661|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // links-noblock-3
    (
        r####"ask turtle 0 [ create-links-with (n-of 3 (other turtles)) ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|996681|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // arrows-to-empty-3
    (
        r####"ask turtle 0 [ create-arrows-to (n-of 3 (other turtles)) [ ] ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|996681|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // links-empty-block-5
    (
        r####"ask turtle 0 [ create-links-with (n-of 5 (other turtles)) [ ] ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|109661|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // links-block-5
    (
        r####"ask turtle 0 [ create-links-with (n-of 5 (other turtles)) [ set w 1 ] ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|197921|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // links-noblock-5
    (
        r####"ask turtle 0 [ create-links-with (n-of 5 (other turtles)) ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|109661|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // arrows-to-empty-5
    (
        r####"ask turtle 0 [ create-arrows-to (n-of 5 (other turtles)) [ ] ] set g2 random 1000000"####,
        r####""####,
        None,
        r####"9|109661|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // upto-nobody
    (
        r####"set g1 up-to-n-of 1 g4"####,
        r####""####,
        None,
        r####"<ArgumentTypeException>|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // upto-number
    (
        r####"set g1 up-to-n-of 1 g1"####,
        r####""####,
        None,
        r####"<ArgumentTypeException>|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // upto-neg-nobody
    (
        r####"set g1 up-to-n-of -1 g4"####,
        r####""####,
        Some(r####"First input to UP-TO-N-OF can't be negative."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // nof-nobody
    (
        r####"set g1 n-of 1 g4"####,
        r####""####,
        Some(r####"N-OF expected input to be a list or agentset but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // bf-nobody
    (
        r####"set g1 bf g4"####,
        r####""####,
        Some(r####"BF expected input to be a string or list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // bl-nobody
    (
        r####"set g1 bl g4"####,
        r####""####,
        Some(r####"BL expected input to be a string or list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // butfirst-nobody
    (
        r####"set g1 butfirst g4"####,
        r####""####,
        Some(r####"BUTFIRST expected input to be a string or list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // butlast-nobody
    (
        r####"set g1 butlast g4"####,
        r####""####,
        Some(r####"BUTLAST expected input to be a string or list but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // bf-empty
    (
        r####"set g1 bf (word g3 "" "")"####,
        r####""####,
        None,
        r####"1 2 3]|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // bf-ok
    (
        r####"set g1 bf g3"####,
        r####""####,
        None,
        r####"[2 3]|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // bl-ok
    (
        r####"set g1 bl g3"####,
        r####""####,
        None,
        r####"[1 2]|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // face-link
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 2 [ face myself ] ]"####,
        r####""####,
        Some(r####"Expected a turtle or a patch but got a link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // face-link2
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask both-ends [ face myself ] ]"####,
        r####""####,
        Some(r####"Expected a turtle or a patch but got a link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // distance-link
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 2 [ set g1 distance myself ] ]"####,
        r####""####,
        Some(r####"Expected a turtle or a patch but got a link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // towards-link
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 2 [ set g1 towards myself ] ]"####,
        r####""####,
        Some(r####"Expected a turtle or a patch but got a link."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // moveto-link
    (
        r####"ask turtle 0 [ create-link-with turtle 1 ] ask link 0 1 [ ask turtle 2 [ move-to myself ] ]"####,
        r####""####,
        Some(r####"you can't move-to a link"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        8,
    ),
    // wmax-mix
    (
        r####"ask turtle 0 [ set b false ] ask turtle 1 [ set b 5 ] ask turtle 2 [ set b 7 ] ask turtle 3 [ set b false ] ask turtle 4 [ set b 7 ] set g3 [who] of turtles with-max [ b ]"####,
        r####""####,
        None,
        r####"9|9|[2 4]|nobody|turtles"####,
        5,
    ),
    // wmin-mix
    (
        r####"ask turtle 0 [ set b false ] ask turtle 1 [ set b 5 ] ask turtle 2 [ set b 7 ] ask turtle 3 [ set b false ] ask turtle 4 [ set b 7 ] set g3 [who] of turtles with-min [ b ]"####,
        r####""####,
        None,
        r####"9|9|[1]|nobody|turtles"####,
        5,
    ),
    // maxone-mix
    (
        r####"ask turtle 0 [ set b false ] ask turtle 1 [ set b 5 ] ask turtle 2 [ set b 7 ] ask turtle 3 [ set b false ] ask turtle 4 [ set b 7 ] set g1 [who] of max-one-of turtles [ b ]"####,
        r####""####,
        None,
        r####"2|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // minone-mix
    (
        r####"ask turtle 0 [ set b false ] ask turtle 1 [ set b 5 ] ask turtle 2 [ set b 7 ] ask turtle 3 [ set b false ] ask turtle 4 [ set b 7 ] set g1 [who] of min-one-of turtles [ b ]"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // maxn-mix
    (
        r####"ask turtle 0 [ set b false ] ask turtle 1 [ set b 5 ] ask turtle 2 [ set b 7 ] ask turtle 3 [ set b false ] ask turtle 4 [ set b 7 ] set g3 [who] of max-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[4 2]|nobody|turtles"####,
        5,
    ),
    // minn-mix
    (
        r####"ask turtle 0 [ set b false ] ask turtle 1 [ set b 5 ] ask turtle 2 [ set b 7 ] ask turtle 3 [ set b false ] ask turtle 4 [ set b 7 ] set g3 [who] of min-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[2 1]|nobody|turtles"####,
        5,
    ),
    // sorton-mix
    (
        r####"ask turtle 0 [ set b false ] ask turtle 1 [ set b 5 ] ask turtle 2 [ set b 7 ] ask turtle 3 [ set b false ] ask turtle 4 [ set b 7 ] set g3 map [ t -> [who] of t ] sort-on [ b ] turtles"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a TRUE/FALSE and a number"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // sum-mix
    (
        r####"ask turtle 0 [ set b false ] ask turtle 1 [ set b 5 ] ask turtle 2 [ set b 7 ] ask turtle 3 [ set b false ] ask turtle 4 [ set b 7 ] set g1 sum [ b ] of turtles"####,
        r####""####,
        None,
        r####"19|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // wmax-allfalse
    (
        r####"ask turtles [ set b false ] set g3 [who] of turtles with-max [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // wmin-allfalse
    (
        r####"ask turtles [ set b false ] set g3 [who] of turtles with-min [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // maxone-allfalse
    (
        r####"ask turtles [ set b false ] set g1 [who] of max-one-of turtles [ b ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // minone-allfalse
    (
        r####"ask turtles [ set b false ] set g1 [who] of min-one-of turtles [ b ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // maxn-allfalse
    (
        r####"ask turtles [ set b false ] set g3 [who] of max-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // minn-allfalse
    (
        r####"ask turtles [ set b false ] set g3 [who] of min-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // sorton-allfalse
    (
        r####"ask turtles [ set b false ] set g3 map [ t -> [who] of t ] sort-on [ b ] turtles"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a TRUE/FALSE and a TRUE/FALSE"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // sum-allfalse
    (
        r####"ask turtles [ set b false ] set g1 sum [ b ] of turtles"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // wmax-allstr
    (
        r####"ask turtles [ set b "x" ] set g3 [who] of turtles with-max [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // wmin-allstr
    (
        r####"ask turtles [ set b "x" ] set g3 [who] of turtles with-min [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // maxone-allstr
    (
        r####"ask turtles [ set b "x" ] set g1 [who] of max-one-of turtles [ b ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // minone-allstr
    (
        r####"ask turtles [ set b "x" ] set g1 [who] of min-one-of turtles [ b ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // maxn-allstr
    (
        r####"ask turtles [ set b "x" ] set g3 [who] of max-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // minn-allstr
    (
        r####"ask turtles [ set b "x" ] set g3 [who] of min-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // sorton-allstr
    (
        r####"ask turtles [ set b "x" ] set g3 map [ t -> [who] of t ] sort-on [ b ] turtles"####,
        r####""####,
        None,
        r####"9|9|[3 0 1 4 2]|nobody|turtles"####,
        5,
    ),
    // sum-allstr
    (
        r####"ask turtles [ set b "x" ] set g1 sum [ b ] of turtles"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // wmax-nobodies
    (
        r####"ask turtles [ set b nobody ] set g3 [who] of turtles with-max [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // wmin-nobodies
    (
        r####"ask turtles [ set b nobody ] set g3 [who] of turtles with-min [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // maxone-nobodies
    (
        r####"ask turtles [ set b nobody ] set g1 [who] of max-one-of turtles [ b ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // minone-nobodies
    (
        r####"ask turtles [ set b nobody ] set g1 [who] of min-one-of turtles [ b ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // maxn-nobodies
    (
        r####"ask turtles [ set b nobody ] set g3 [who] of max-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // minn-nobodies
    (
        r####"ask turtles [ set b nobody ] set g3 [who] of min-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // sorton-nobodies
    (
        r####"ask turtles [ set b nobody ] set g3 map [ t -> [who] of t ] sort-on [ b ] turtles"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on NOBODY and NOBODY"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // sum-nobodies
    (
        r####"ask turtles [ set b nobody ] set g1 sum [ b ] of turtles"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // wmax-lists
    (
        r####"ask turtles [ set b (list 1) ] set g3 [who] of turtles with-max [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // wmin-lists
    (
        r####"ask turtles [ set b (list 1) ] set g3 [who] of turtles with-min [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // maxone-lists
    (
        r####"ask turtles [ set b (list 1) ] set g1 [who] of max-one-of turtles [ b ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // minone-lists
    (
        r####"ask turtles [ set b (list 1) ] set g1 [who] of min-one-of turtles [ b ]"####,
        r####""####,
        Some(
            r####"OF expected input to be a turtle agentset or turtle but got NOBODY instead."####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // maxn-lists
    (
        r####"ask turtles [ set b (list 1) ] set g3 [who] of max-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // minn-lists
    (
        r####"ask turtles [ set b (list 1) ] set g3 [who] of min-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[]|nobody|turtles"####,
        5,
    ),
    // sorton-lists
    (
        r####"ask turtles [ set b (list 1) ] set g3 map [ t -> [who] of t ] sort-on [ b ] turtles"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a list and a list"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // sum-lists
    (
        r####"ask turtles [ set b (list 1) ] set g1 sum [ b ] of turtles"####,
        r####""####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // wmax-strnum
    (
        r####"ask turtle 0 [ set b "x" ] ask turtle 1 [ set b 3 ] ask turtle 2 [ set b 3 ] ask turtle 3 [ set b 9 ] ask turtle 4 [ set b "y" ] set g3 [who] of turtles with-max [ b ]"####,
        r####""####,
        None,
        r####"9|9|[3]|nobody|turtles"####,
        5,
    ),
    // wmin-strnum
    (
        r####"ask turtle 0 [ set b "x" ] ask turtle 1 [ set b 3 ] ask turtle 2 [ set b 3 ] ask turtle 3 [ set b 9 ] ask turtle 4 [ set b "y" ] set g3 [who] of turtles with-min [ b ]"####,
        r####""####,
        None,
        r####"9|9|[1 2]|nobody|turtles"####,
        5,
    ),
    // maxone-strnum
    (
        r####"ask turtle 0 [ set b "x" ] ask turtle 1 [ set b 3 ] ask turtle 2 [ set b 3 ] ask turtle 3 [ set b 9 ] ask turtle 4 [ set b "y" ] set g1 [who] of max-one-of turtles [ b ]"####,
        r####""####,
        None,
        r####"3|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // minone-strnum
    (
        r####"ask turtle 0 [ set b "x" ] ask turtle 1 [ set b 3 ] ask turtle 2 [ set b 3 ] ask turtle 3 [ set b 9 ] ask turtle 4 [ set b "y" ] set g1 [who] of min-one-of turtles [ b ]"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // maxn-strnum
    (
        r####"ask turtle 0 [ set b "x" ] ask turtle 1 [ set b 3 ] ask turtle 2 [ set b 3 ] ask turtle 3 [ set b 9 ] ask turtle 4 [ set b "y" ] set g3 [who] of max-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[1 3]|nobody|turtles"####,
        5,
    ),
    // minn-strnum
    (
        r####"ask turtle 0 [ set b "x" ] ask turtle 1 [ set b 3 ] ask turtle 2 [ set b 3 ] ask turtle 3 [ set b 9 ] ask turtle 4 [ set b "y" ] set g3 [who] of min-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[2 1]|nobody|turtles"####,
        5,
    ),
    // sorton-strnum
    (
        r####"ask turtle 0 [ set b "x" ] ask turtle 1 [ set b 3 ] ask turtle 2 [ set b 3 ] ask turtle 3 [ set b 9 ] ask turtle 4 [ set b "y" ] set g3 map [ t -> [who] of t ] sort-on [ b ] turtles"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a string and a number"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // sum-strnum
    (
        r####"ask turtle 0 [ set b "x" ] ask turtle 1 [ set b 3 ] ask turtle 2 [ set b 3 ] ask turtle 3 [ set b 9 ] ask turtle 4 [ set b "y" ] set g1 sum [ b ] of turtles"####,
        r####""####,
        None,
        r####"15|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // wmax-truefalse
    (
        r####"ask turtle 0 [ set b true ] ask turtle 1 [ set b false ] ask turtle 2 [ set b true ] ask turtle 3 [ set b 1 ] ask turtle 4 [ set b 2 ] set g3 [who] of turtles with-max [ b ]"####,
        r####""####,
        None,
        r####"9|9|[4]|nobody|turtles"####,
        5,
    ),
    // wmin-truefalse
    (
        r####"ask turtle 0 [ set b true ] ask turtle 1 [ set b false ] ask turtle 2 [ set b true ] ask turtle 3 [ set b 1 ] ask turtle 4 [ set b 2 ] set g3 [who] of turtles with-min [ b ]"####,
        r####""####,
        None,
        r####"9|9|[3]|nobody|turtles"####,
        5,
    ),
    // maxone-truefalse
    (
        r####"ask turtle 0 [ set b true ] ask turtle 1 [ set b false ] ask turtle 2 [ set b true ] ask turtle 3 [ set b 1 ] ask turtle 4 [ set b 2 ] set g1 [who] of max-one-of turtles [ b ]"####,
        r####""####,
        None,
        r####"4|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // minone-truefalse
    (
        r####"ask turtle 0 [ set b true ] ask turtle 1 [ set b false ] ask turtle 2 [ set b true ] ask turtle 3 [ set b 1 ] ask turtle 4 [ set b 2 ] set g1 [who] of min-one-of turtles [ b ]"####,
        r####""####,
        None,
        r####"3|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // maxn-truefalse
    (
        r####"ask turtle 0 [ set b true ] ask turtle 1 [ set b false ] ask turtle 2 [ set b true ] ask turtle 3 [ set b 1 ] ask turtle 4 [ set b 2 ] set g3 [who] of max-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[3 4]|nobody|turtles"####,
        5,
    ),
    // minn-truefalse
    (
        r####"ask turtle 0 [ set b true ] ask turtle 1 [ set b false ] ask turtle 2 [ set b true ] ask turtle 3 [ set b 1 ] ask turtle 4 [ set b 2 ] set g3 [who] of min-n-of 2 turtles [ b ]"####,
        r####""####,
        None,
        r####"9|9|[4 3]|nobody|turtles"####,
        5,
    ),
    // sorton-truefalse
    (
        r####"ask turtle 0 [ set b true ] ask turtle 1 [ set b false ] ask turtle 2 [ set b true ] ask turtle 3 [ set b 1 ] ask turtle 4 [ set b 2 ] set g3 map [ t -> [who] of t ] sort-on [ b ] turtles"####,
        r####""####,
        Some(
            r####"SORT-ON works on numbers, strings, or agents of the same type, but not on a TRUE/FALSE and a TRUE/FALSE"####,
        ),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // sum-truefalse
    (
        r####"ask turtle 0 [ set b true ] ask turtle 1 [ set b false ] ask turtle 2 [ set b true ] ask turtle 3 [ set b 1 ] ask turtle 4 [ set b 2 ] set g1 sum [ b ] of turtles"####,
        r####""####,
        None,
        r####"3|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // m2
    (
        r####"set g3 [ plain who ] of turtles"####,
        r####"to-report mixed [ v ] if v = 0 [ ask other turtles [ die ] ] report v end
to-report plain [ v ] report v end
to-report mixed2 [ v ] if v = 0 [ ask other turtles [ die ] ] let z v + 1 report z end
to-report mixedpatch [ v ] if v = 0 [ ask other turtles [ die ] ] ask patch-here [ ] report v end
to-report mixedself [ v ] if v = 0 [ ask other turtles [ die ] ] report [who] of self end"####,
        None,
        r####"9|9|[1 0 3 2 4]|nobody|turtles"####,
        5,
    ),
    // m3
    (
        r####"set g1 count turtles with [ mixed who >= 0 ]"####,
        r####"to-report mixed [ v ] if v = 0 [ ask other turtles [ die ] ] report v end
to-report plain [ v ] report v end
to-report mixed2 [ v ] if v = 0 [ ask other turtles [ die ] ] let z v + 1 report z end
to-report mixedpatch [ v ] if v = 0 [ ask other turtles [ die ] ] ask patch-here [ ] report v end
to-report mixedself [ v ] if v = 0 [ ask other turtles [ die ] ] report [who] of self end"####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // m4
    (
        r####"set g3 [ mixed a ] of turtles"####,
        r####"to-report mixed [ v ] if v = 0 [ ask other turtles [ die ] ] report v end
to-report plain [ v ] report v end
to-report mixed2 [ v ] if v = 0 [ ask other turtles [ die ] ] let z v + 1 report z end
to-report mixedpatch [ v ] if v = 0 [ ask other turtles [ die ] ] ask patch-here [ ] report v end
to-report mixedself [ v ] if v = 0 [ ask other turtles [ die ] ] report [who] of self end"####,
        None,
        r####"9|9|[3 7 5 1 9]|nobody|turtles"####,
        5,
    ),
    // m19
    (
        r####"ask turtles [ set g1 mixed who ]"####,
        r####"to-report mixed [ v ] if v = 0 [ ask other turtles [ die ] ] report v end
to-report plain [ v ] report v end
to-report mixed2 [ v ] if v = 0 [ ask other turtles [ die ] ] let z v + 1 report z end
to-report mixedpatch [ v ] if v = 0 [ ask other turtles [ die ] ] ask patch-here [ ] report v end
to-report mixedself [ v ] if v = 0 [ ask other turtles [ die ] ] report [who] of self end"####,
        None,
        r####"0|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // m25
    (
        r####"set g1 count turtles with [ (mixed who) = 0 ]"####,
        r####"to-report mixed [ v ] if v = 0 [ ask other turtles [ die ] ] report v end
to-report plain [ v ] report v end
to-report mixed2 [ v ] if v = 0 [ ask other turtles [ die ] ] let z v + 1 report z end
to-report mixedpatch [ v ] if v = 0 [ ask other turtles [ die ] ] ask patch-here [ ] report v end
to-report mixedself [ v ] if v = 0 [ ask other turtles [ die ] ] report [who] of self end"####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // m27
    (
        r####"set g3 map [ t -> [ mixed who ] of t ] sort turtles"####,
        r####"to-report mixed [ v ] if v = 0 [ ask other turtles [ die ] ] report v end
to-report plain [ v ] report v end
to-report mixed2 [ v ] if v = 0 [ ask other turtles [ die ] ] let z v + 1 report z end
to-report mixedpatch [ v ] if v = 0 [ ask other turtles [ die ] ] ask patch-here [ ] report v end
to-report mixedself [ v ] if v = 0 [ ask other turtles [ die ] ] report [who] of self end"####,
        Some(r####"That turtle is dead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u1
    (
        r####"set g1 up-to-n-of 1 nobody"####,
        r####""####,
        None,
        r####"<ArgumentTypeException>|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u2
    (
        r####"set g1 up-to-n-of 0 nobody"####,
        r####""####,
        None,
        r####"<ArgumentTypeException>|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u3
    (
        r####"set g1 up-to-n-of -1 nobody"####,
        r####""####,
        Some(r####"First input to UP-TO-N-OF can't be negative."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u4
    (
        r####"set g1 up-to-n-of 1 g4"####,
        r####""####,
        None,
        r####"<ArgumentTypeException>|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u5
    (
        r####"set g1 n-of 1 nobody"####,
        r####""####,
        Some(r####"N-OF expected input to be a list or agentset but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u6
    (
        r####"set g1 n-of 0 nobody"####,
        r####""####,
        Some(r####"N-OF expected input to be a list or agentset but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u7
    (
        r####"set g1 one-of nobody"####,
        r####""####,
        Some(r####"ONE-OF expected input to be a list or agentset but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u8
    (
        r####"set g1 max-n-of 1 nobody [ 1 ]"####,
        r####""####,
        Some(r####"MAX-N-OF expected input to be an agentset but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u10
    (
        r####"set g1 up-to-n-of 0 (list 1 2)"####,
        r####""####,
        None,
        r####"[]|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u11
    (
        r####"set g1 up-to-n-of -1 (list 1 2)"####,
        r####""####,
        Some(r####"First input to UP-TO-N-OF can't be negative."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u12
    (
        r####"set g1 up-to-n-of -1 turtles"####,
        r####""####,
        Some(r####"First input to UP-TO-N-OF can't be negative."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u13
    (
        r####"set g1 up-to-n-of 1.5 turtles"####,
        r####""####,
        None,
        r####"(agentset, 1 turtle)|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u14
    (
        r####"set g1 up-to-n-of 1.5 g4"####,
        r####""####,
        None,
        r####"<ArgumentTypeException>|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u16
    (
        r####"set g1 up-to-n-of nobody turtles"####,
        r####""####,
        Some(r####"UP-TO-N-OF expected input to be a number but got NOBODY instead."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u17
    (
        r####"set g1 up-to-n-of -1 g4"####,
        r####""####,
        Some(r####"First input to UP-TO-N-OF can't be negative."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        5,
    ),
    // u18
    (
        r####"set g1 up-to-n-of 1 g1"####,
        r####""####,
        None,
        r####"<ArgumentTypeException>|9|[1 2 3]|nobody|turtles"####,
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
