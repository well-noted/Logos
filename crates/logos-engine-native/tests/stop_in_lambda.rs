//! `stop` written in an anonymous procedure ends the whole procedure around it when the agent running the anonymous procedure is the one running that procedure; run by another agent it ends the procedure and the refusal ("this code can't be run by a turtle, only by the observer") comes when the command ends, or it ends only the anonymous procedure when its procedure's agent isn't the observer.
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
    // foreach-stop
    (
        r####"foreach [1 2] [ x -> set g1 x stop ] set g2 6"####,
        r####""####,
        None,
        r####"1|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-foreach-stop
    (
        r####"ask turtles [ foreach [1 2] [ x -> stop ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-patches-foreach-stop
    (
        r####"ask patches [ foreach [1 2] [ x -> stop ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-ask-stop
    (
        r####"foreach [1 2] [ x -> ask turtles [ stop ] set g1 5 ] set g2 6"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-ask-stop2
    (
        r####"foreach [1 2] [ x -> ask turtles [ stop ] ] set g2 6"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-ask-stop3
    (
        r####"foreach [1 2] [ x -> ask turtles [ set g1 g1 + 1 stop ] set g3 lput g1 g3 ] set g2 6"####,
        r####""####,
        None,
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-ask-while-stop
    (
        r####"foreach [1 2] [ x -> ask turtles [ while [true] [ stop ] ] set g1 5 ] set g2 6"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-create-stop
    (
        r####"foreach [1 2] [ x -> create-turtles 1 [ stop ] set g1 5 ] set g2 6"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-ask-stop-cnt
    (
        r####"foreach [1 2] [ x -> ask turtles [ set g1 g1 + 1 stop set g1 g1 + 100 ] ] set g2 6"####,
        r####""####,
        None,
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-ask-stop
    (
        r####"ask turtle 0 [ ask turtles [ stop ] set g1 5 ] set g2 6"####,
        r####""####,
        Some(r####"Only the observer can ASK the set of all turtles."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // repeat-ask-stop
    (
        r####"repeat 2 [ ask turtles [ stop ] set g1 g1 + 1 ] set g2 6"####,
        r####""####,
        None,
        r####"11|6|[1 2 3]|nobody|turtles"####,
    ),
    // map-stop
    (
        r####"set g3 map [ x -> x ] [1 2] set g1 5"####,
        r####""####,
        None,
        r####"5|9|[1 2]|nobody|turtles"####,
    ),
    // foreach-repeat-stop
    (
        r####"foreach [1 2] [ x -> repeat 2 [ set g1 g1 + 1 stop ] set g1 g1 + 10 ] set g2 6"####,
        r####""####,
        None,
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-if-stop
    (
        r####"foreach [1 2] [ x -> if x = 1 [ stop ] set g1 g1 + 1 ] set g2 6"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-proc-stop
    (
        r####"foreach [1 2] [ x -> stopper ] set g2 6"####,
        r####"to stopper
  set g1 g1 + 1
  stop
end
"####,
        None,
        r####"11|6|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-nested-lambda-stop
    (
        r####"foreach [1 2] [ x -> foreach [3 4] [ y -> stop ] set g1 5 ] set g2 6"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-in-proc-in-foreach-stop
    (
        r####"foreach [1 2] [ x -> askstop ] set g2 6"####,
        r####"to askstop
  ask turtles [ stop ]
  set g1 g1 + 1
end
"####,
        None,
        r####"11|6|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-in-proc-stop
    (
        r####"foo set g2 6"####,
        r####"to foo
  foreach [1 2] [ x -> stop ]
  set g1 5
end
"####,
        None,
        r####"9|6|[1 2 3]|nobody|turtles"####,
    ),
    // ask-foreach-ask-stop
    (
        r####"ask turtles [ foreach [1 2] [ x -> ask patches [ stop ] ] ]"####,
        r####""####,
        Some(r####"Only the observer can ASK the set of all patches."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // run-stop
    (
        r####"run [ -> stop ] set g1 5"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-run-stop
    (
        r####"ask turtles [ run [ -> stop ] ]"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // foreach-hatch-stop
    (
        r####"foreach [1 2] [ x -> ask turtle 0 [ hatch 1 [ stop ] ] set g1 5 ] set g2 6"####,
        r####""####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-patches-foreach-ask-stop
    (
        r####"ask patches [ foreach [1] [ x -> ask turtles [ stop ] ] ]"####,
        r####""####,
        Some(r####"Only the observer can ASK the set of all turtles."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // patches-foreach-ask-stop
    (
        r####"ask patches [ foreach [1] [ x -> ask turtles [ set g1 g1 + 1 stop ] set g2 g2 + 1 ] set g3 lput 7 g3 ] set g5 9"####,
        r####""####,
        Some(r####"Only the observer can ASK the set of all turtles."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // turtle-foreach-ask-stop
    (
        r####"ask turtle 0 [ foreach [1] [ x -> ask turtles [ set g1 g1 + 1 stop ] set g2 g2 + 1 ] set g3 lput 7 g3 ] set g5 9"####,
        r####""####,
        Some(r####"Only the observer can ASK the set of all turtles."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // turtle-calls-proc-with-foreach-stop
    (
        r####"ask turtles [ foo ] set g2 6"####,
        r####"to foo
  set g1 g1 + 1
  foreach [1 2] [ x -> stop ]
  set g1 g1 + 10
end
"####,
        None,
        r####"14|6|[1 2 3]|nobody|turtles"####,
    ),
    // proc-from-turtle-foreach-ask-stop
    (
        r####"ask turtle 0 [ foo ] set g2 6"####,
        r####"to foo
  set g1 g1 + 1
  foreach [1 2] [ x -> ask turtles [ stop ] ]
  set g1 g1 + 10
end
"####,
        Some(r####"Only the observer can ASK the set of all turtles."####),
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // turtle-let-run-stop
    (
        r####"ask turtle 0 [ let f [ -> stop ] run f ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // observer-let-run-stop
    (
        r####"let f [ -> set g1 7 stop set g1 8 ] run f set g2 6"####,
        r####""####,
        None,
        r####"7|9|[1 2 3]|nobody|turtles"####,
    ),
    // observer-foreach-if-stop-sum
    (
        r####"foreach [1 2 3] [ x -> set g1 g1 + x if x = 2 [ stop ] ] set g2 6"####,
        r####""####,
        None,
        r####"12|9|[1 2 3]|nobody|turtles"####,
    ),
    // hatch-in-foreach-stop
    (
        r####"foreach [1 2 3] [ x -> ask turtle 0 [ hatch 1 [ set g1 g1 + 1 stop set g1 g1 + 100 ] ] ] set g2 6"####,
        r####""####,
        None,
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-while-in-lambda
    (
        r####"foreach [1 2] [ x -> ask turtles [ while [true] [ set g1 g1 + 1 stop ] ] ] set g2 6"####,
        r####""####,
        None,
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // repeat-in-lambda
    (
        r####"foreach [1 2] [ x -> repeat 3 [ set g1 g1 + 1 stop ] ] set g2 6"####,
        r####""####,
        None,
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // lambda-ask-in-ask
    (
        r####"foreach [1 2] [ x -> ask turtle 0 [ ask turtles [ set g1 g1 + 1 stop ] ] ] set g2 6"####,
        r####""####,
        Some(r####"Only the observer can ASK the set of all turtles."####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // lambda-ask-with-lambda-inside
    (
        r####"foreach [1 2] [ x -> ask turtles [ foreach [3] [ y -> set g1 g1 + 1 stop ] set g1 g1 + 100 ] ] set g2 6"####,
        r####""####,
        None,
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-lambda-stop-inside-proc-lambda-hatch
    (
        r####"ask turtle 0 [ foo ] set g2 6"####,
        r####"to foo
  foreach [1 2] [ x -> hatch 1 [ stop ] set g1 g1 + 1 ]
  set g1 g1 + 10
end
"####,
        None,
        r####"9|6|[1 2 3]|nobody|turtles"####,
    ),
    // ask-patch-proc-stop-lambda
    (
        r####"ask patch 0 0 [ foo ] set g2 6"####,
        r####"to foo
  foreach [1] [ x -> stop ]
  set g1 g1 + 10
end
"####,
        None,
        r####"9|6|[1 2 3]|nobody|turtles"####,
    ),
    // crt-foreach-stop
    (
        r####"crt 1 [ foreach [1 2] [ x -> stop ] ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-run-in-patch
    (
        r####"ask patch 0 0 [ run [ -> stop ] ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-ifelse-lambda-no-stop
    (
        r####"ask turtles [ foreach [1 2] [ x -> set g1 g1 + 1 ] ]"####,
        r####""####,
        None,
        r####"19|9|[1 2 3]|nobody|turtles"####,
    ),
    // every-foreach-stop
    (
        r####"foreach [1 2] [ x -> every 0 [ set g1 g1 + 1 stop ] ] set g2 6"####,
        r####""####,
        None,
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // foo-observer-and-turtle-and-patch
    (
        r####"foo ask turtle 0 [ foo ] ask patch 0 0 [ foo ] set g2 6"####,
        r####"to foo
  foreach [1] [ x -> set g1 g1 + 1 stop ]
  set g1 g1 + 10
end
"####,
        None,
        r####"12|6|[1 2 3]|nobody|turtles"####,
    ),
    // foo2-observer-run-by-turtle
    (
        r####"foo2 set g2 6"####,
        r####"to foo2
  let f [ -> stop ]
  ask turtle 1 [ run f ]
  set g1 g1 + 1
end
"####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"9|6|[1 2 3]|nobody|turtles"####,
    ),
    // foo2-turtle-run-by-patch
    (
        r####"ask turtle 0 [ foo2 ] set g2 6"####,
        r####"to foo2
  let f [ -> stop ]
  ask patch 0 0 [ run f ]
  set g1 g1 + 1
end
"####,
        None,
        r####"10|6|[1 2 3]|nobody|turtles"####,
    ),
    // foo2-turtle-run-by-turtle
    (
        r####"ask turtle 0 [ foo2 ] set g2 6"####,
        r####"to foo2
  let f [ -> stop ]
  ask turtle 1 [ run f ]
  set g1 g1 + 1
end
"####,
        None,
        r####"10|6|[1 2 3]|nobody|turtles"####,
    ),
    // foo2-patch-run-by-turtle
    (
        r####"ask patch 0 0 [ foo2 ] set g2 6"####,
        r####"to foo2
  let f [ -> stop ]
  ask turtle 1 [ run f ]
  set g1 g1 + 1
end
"####,
        None,
        r####"10|6|[1 2 3]|nobody|turtles"####,
    ),
    // foo3-turtle-ask-stop-in-lambda
    (
        r####"ask turtle 0 [ foo3 ] set g2 6"####,
        r####"to foo3
  foreach [1 2] [ x -> ask turtle 1 [ set g1 g1 + 1 stop ] set g1 g1 + 100 ]
  set g1 g1 + 10
end
"####,
        None,
        r####"10|6|[1 2 3]|nobody|turtles"####,
    ),
    // foo3-observer
    (
        r####"foo3 set g2 6"####,
        r####"to foo3
  foreach [1 2] [ x -> ask turtle 1 [ set g1 g1 + 1 stop ] set g1 g1 + 100 ]
  set g1 g1 + 10
end
"####,
        None,
        r####"10|6|[1 2 3]|nobody|turtles"####,
    ),
    // foo4-proc-in-lambda-ask-stop
    (
        r####"foo4 set g2 6"####,
        r####"to foo4
  foreach [1 2] [ x -> ask turtle 1 [ foo5 ] set g1 g1 + 100 ]
  set g1 g1 + 10
end
to foo5
 set g1 g1 + 1
 stop
 set g1 g1 + 1000
end
"####,
        None,
        r####"221|6|[1 2 3]|nobody|turtles"####,
    ),
    // link-foreach-stop
    (
        r####"ask turtle 0 [ create-arrow-to turtle 1 ] ask links [ foreach [1] [ x -> stop ] ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // link-run-stop
    (
        r####"ask turtle 0 [ create-arrow-to turtle 1 ] ask links [ run [ -> stop ] ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a link, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // nested-lambda-stop-direct
    (
        r####"foreach [1] [ x -> foreach [2] [ y -> set g1 g1 + 1 stop ] set g1 g1 + 100 ] set g2 6"####,
        r####""####,
        None,
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-turtle-nested-lambda
    (
        r####"ask turtle 0 [ foreach [1] [ x -> foreach [2] [ y -> stop ] ] ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-turtle-lambda-ask-stop
    (
        r####"ask turtle 0 [ foreach [1] [ x -> ask turtle 1 [ set g1 g1 + 1 stop ] set g1 g1 + 100 ] set g1 g1 + 1000 ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-patch-lambda-ask-stop
    (
        r####"ask patch 0 0 [ foreach [1] [ x -> ask turtle 1 [ set g1 g1 + 1 stop ] set g1 g1 + 100 ] set g1 g1 + 1000 ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by the observer"####),
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // map-ask-stop
    (
        r####"ask patch 0 0 [ set g3 map [ x -> x ] [1 2] ask turtle 1 [ set g1 g1 + 1 stop ] set g1 g1 + 100 ] set g2 6"####,
        r####""####,
        None,
        r####"110|6|[1 2]|nobody|turtles"####,
    ),
    // while-lambda-stop
    (
        r####"while [g1 < 12] [ foreach [1] [ x -> set g1 g1 + 1 stop ] set g1 g1 + 100 ] set g2 6"####,
        r####""####,
        None,
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // with-lambda-inside-reporter-ask
    (
        r####"ask turtle 0 [ foreach [1] [ x -> if any? turtles with [ true ] [ stop ] ] set g1 5 ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-turtle-run-ask-stop
    (
        r####"ask turtle 0 [ run [ -> ask turtle 1 [ stop ] set g1 5 ] set g1 g1 + 1000 ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
    ),
    // ask-patch-lambda-direct-stop-set
    (
        r####"ask patch 0 0 [ foreach [1] [ x -> set g1 g1 + 1 stop ] set g1 g1 + 1000 ] set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a patch, only by the observer"####),
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // p1-after
    (
        r####"foo2 set g2 6 set g1 g1 + 1000"####,
        r####"to foo2
  let f [ -> stop ]
  ask turtle 1 [ run f ]
  set g1 g1 + 1
end
"####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"1009|6|[1 2 3]|nobody|turtles"####,
    ),
    // p3-carefully
    (
        r####"carefully [ foo2 ] [ set g3 lput error-message g3 ] set g2 6"####,
        r####"to foo2
  let f [ -> stop ]
  ask turtle 1 [ run f ]
  set g1 g1 + 1
end
"####,
        None,
        r####"10|6|[1 2 3]|nobody|turtles"####,
    ),
    // p4-nested-proc
    (
        r####"foo6 set g2 6 set g1 g1 + 1000"####,
        r####"to foo2
  let f [ -> stop ]
  ask turtle 1 [ run f ]
  set g1 g1 + 1
end
to foo6
  foo2
  set g1 g1 + 500
end
"####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"1509|6|[1 2 3]|nobody|turtles"####,
    ),
    // p5-ask-after
    (
        r####"foo2 ask turtle 2 [ set g1 g1 + 1 ] set g2 6"####,
        r####"to foo2
  let f [ -> stop ]
  ask turtle 1 [ run f ]
  set g1 g1 + 1
end
"####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"10|6|[1 2 3]|nobody|turtles"####,
    ),
    // p6-two-asks
    (
        r####"foo7 set g2 6"####,
        r####"to foo7
  let f [ -> stop ]
  ask turtle 1 [ run f ]
  set g1 g1 + 1
  ask turtle 2 [ run f ]
  set g1 g1 + 1
end
"####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"9|6|[1 2 3]|nobody|turtles"####,
    ),
    // p7-in-ask-body
    (
        r####"foo8 set g2 6"####,
        r####"to foo8
  let f [ -> stop ]
  ask turtle 1 [ set g1 g1 + 1 run f set g1 g1 + 100 ]
  set g1 g1 + 1000
end
"####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"10|6|[1 2 3]|nobody|turtles"####,
    ),
    // p8-main-ask
    (
        r####"let f [ -> stop ] ask turtle 1 [ set g1 g1 + 1 run f set g1 g1 + 100 ] set g1 g1 + 1000 set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // p9-main-ask-both
    (
        r####"let f [ -> stop ] ask turtles [ set g1 g1 + 1 run f set g1 g1 + 100 ] set g1 g1 + 1000 set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // p10-ask-main-lambda-inside
    (
        r####"ask turtle 1 [ foreach [1] [ x -> set g1 g1 + 1 stop ] set g1 g1 + 100 ] set g1 g1 + 1000 set g2 6"####,
        r####""####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"10|9|[1 2 3]|nobody|turtles"####,
    ),
    // p11-foo-calls-ask-lambda
    (
        r####"foo9 set g2 6"####,
        r####"to foo9
  ask turtle 1 [ foreach [1] [ x -> set g1 g1 + 1 stop ] set g1 g1 + 100 ]
  set g1 g1 + 1000
end
"####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"10|6|[1 2 3]|nobody|turtles"####,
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
