//! An agent killed during an `ask` before its turn: the shuffled walk's draws and the agents'
//! own draws come in NetLogo 7.0.4's order (`random::ShuffledOrder`). Over all turtles, all
//! links or a breed, the walk fetches the next member one step ahead and passes a dead one over
//! only when its turn comes; passing over the dead while fetching would take the step
//! past a killed member before the killer's own draws (Bug Hunt Predators, Wolf Sheep Simple 5,
//! Hardy Weinberg and six more library models part from NetLogo that way). Over a set made for
//! the occasion (`with`, `turtle-set`, `link-set`) NetLogo passes the dead over while
//! fetching (Connected Chemistry Reversible Reaction and Current in a Semiconductor
//! need that).
//!
//! Each case is a probe model run as `random-seed 7 setup`, then `go` three times, and its
//! `trace` global as NetLogo 7.0.4 left it, recorded over the bridge (2026-11-16, black-box:
//! only its behavior was observed). Numbers are as recorded; `-1` stands for the `"|"` marking a
//! new tick. The `r` cases kill the turtle 1, 2 or 3 places after the killer's `who`, so the
//! killed one is fetched, not yet reached, or already visited; `k4` is a reduced
//! repro (`min-one-of other turtles [ who ]`); `k5` kills links during `ask links`. The `a`
//! cases are `r2`, `k4` and `k5` over a breed and over sets made with `with`, `turtle-set` and
//! `link-set`.

mod common;

use common::blank;
use logos_engine_native::Value;

fn numbers(value: &Value, out: &mut Vec<i64>) {
    match value {
        Value::Number(n) => out.push(*n as i64),
        Value::String(s) if &**s == "|" => out.push(-1),
        Value::List(items) => items.iter().for_each(|v| numbers(v, out)),
        other => panic!("{other:?} is not a number, \"|\" or a list"),
    }
}

/// The probe's `trace` after `random-seed 7 setup` and three `go`s.
fn trace(code: &str) -> Vec<i64> {
    let mut m = blank(code);
    m.run("random-seed 7 setup").unwrap();
    for _ in 0..3 {
        m.run("go").unwrap();
    }
    let mut out = Vec::new();
    numbers(&m.report("trace").unwrap(), &mut out);
    out
}

const CASES: &[(&str, &str, &[i64])] = &[
    (
        "r1-kill-ahead",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca reset-ticks set trace [] end
to go
  ct crt 6
  set trace lput "|" trace
  ask turtles [ set trace lput who trace
    if who = (ticks mod 6) [ ask turtle ((ticks + 1) mod 6) [ die ] ]
    set trace lput random 100 trace ]
  tick
end"#,
        &[
            -1, 4, 41, 0, 47, 3, 28, 2, 2, 5, 85, -1, 4, 80, 5, 56, 1, 10, 3, 91, 0, 77, -1, 3, 20,
            5, 66, 1, 22, 2, 14, 0, 89, 4, 93,
        ],
    ),
    (
        "r2-kill-ahead",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca reset-ticks set trace [] end
to go
  ct crt 6
  set trace lput "|" trace
  ask turtles [ set trace lput who trace
    if who = (ticks mod 6) [ ask turtle ((ticks + 2) mod 6) [ die ] ]
    set trace lput random 100 trace ]
  tick
end"#,
        &[
            -1, 4, 41, 0, 47, 3, 28, 5, 2, 1, 85, -1, 4, 80, 5, 56, 1, 10, 2, 91, 0, 77, -1, 3, 20,
            5, 66, 1, 22, 2, 14, 0, 89,
        ],
    ),
    (
        "r3-kill-ahead",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca reset-ticks set trace [] end
to go
  ct crt 6
  set trace lput "|" trace
  ask turtles [ set trace lput who trace
    if who = (ticks mod 6) [ ask turtle ((ticks + 3) mod 6) [ die ] ]
    set trace lput random 100 trace ]
  tick
end"#,
        &[
            -1, 4, 41, 0, 47, 2, 67, 5, 2, 1, 85, -1, 4, 80, 5, 56, 1, 10, 2, 91, 3, 77, 0, 33, -1,
            1, 4, 5, 23, 0, 88, 2, 89, 4, 93, 3, 45,
        ],
    ),
    (
        "k4-kill-next-who",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca crt 100 [ setxy random-xcor random-ycor ] reset-ticks set trace [] end
to go
  if count turtles < 30 [ crt 50 ]
  ask turtles [ rt random 90 if random-float 1 < 0.1 [ ask min-one-of other turtles [ who ] [ die ] ] ]
  set trace lput (list count turtles sum [heading] of turtles random 1000000) trace
  tick
end"#,
        &[92, 16592, 709716, 86, 15194, 468354, 79, 14236, 566510],
    ),
    (
        "k5-links",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca crt 8 ask turtles [ create-links-with other turtles ] reset-ticks set trace [] end
to go
  ask links [ set trace lput random 100 trace if random 4 = 0 [ ask one-of other links [ die ] ] ]
  set trace lput "|" trace
  tick
end"#,
        &[
            23, 18, 12, 96, 92, 53, 33, 90, 26, 70, 44, 25, 46, 38, 47, 78, 2, 54, 37, 93, 58, 59,
            68, 72, 21, 88, -1, 78, 44, 35, 99, 50, 72, 74, 66, 71, 64, 76, 52, 69, 77, 21, 48, 73,
            48, 12, 31, 88, 56, 5, -1, 8, 89, 11, 84, 48, 47, 82, 30, 50, 72, 25, 82, 29, 31, 91,
            70, 24, 67, 22, -1,
        ],
    ),
    (
        "a2-breed",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca reset-ticks set trace [] end
to go
  ct create-bugs 6
  set trace lput "|" trace
  ask bugs [ set trace lput who trace
    if who = (ticks mod 6) [ ask turtle ((ticks + 2) mod 6) [ die ] ]
    set trace lput random 100 trace ]
  tick
end"#,
        &[
            -1, 4, 41, 0, 47, 3, 28, 5, 2, 1, 85, -1, 4, 80, 5, 56, 1, 10, 2, 91, 0, 77, -1, 3, 20,
            5, 66, 1, 22, 2, 14, 0, 89,
        ],
    ),
    (
        "a2-with",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca reset-ticks set trace [] end
to go
  ct crt 6
  set trace lput "|" trace
  ask turtles with [ true ] [ set trace lput who trace
    if who = (ticks mod 6) [ ask turtle ((ticks + 2) mod 6) [ die ] ]
    set trace lput random 100 trace ]
  tick
end"#,
        &[
            -1, 4, 41, 0, 47, 3, 67, 5, 2, 1, 85, -1, 4, 80, 5, 56, 1, 10, 2, 91, 0, 77, -1, 3, 20,
            5, 66, 1, 22, 2, 14, 0, 89,
        ],
    ),
    (
        "a2-turtle-set",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca reset-ticks set trace [] end
to go
  ct crt 6
  set trace lput "|" trace
  ask (turtle-set turtles) [ set trace lput who trace
    if who = (ticks mod 6) [ ask turtle ((ticks + 2) mod 6) [ die ] ]
    set trace lput random 100 trace ]
  tick
end"#,
        &[
            -1, 4, 41, 0, 47, 3, 67, 5, 2, 1, 85, -1, 4, 80, 5, 56, 1, 10, 2, 91, 0, 77, -1, 3, 20,
            5, 66, 1, 22, 2, 14, 0, 89,
        ],
    ),
    (
        "a4-with",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca crt 100 [ setxy random-xcor random-ycor ] reset-ticks set trace [] end
to go
  if count turtles < 30 [ crt 50 ]
  ask turtles with [ true ] [ rt random 90 if random-float 1 < 0.1 [ ask min-one-of other turtles [ who ] [ die ] ] ]
  set trace lput (list count turtles sum [heading] of turtles random 1000000) trace
  tick
end"#,
        &[91, 16433, 709716, 86, 15678, 621264, 77, 13611, 228937],
    ),
    (
        "a5-links-with",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca crt 8 ask turtles [ create-links-with other turtles ] reset-ticks set trace [] end
to go
  ask links with [ true ] [ set trace lput random 100 trace if random 4 = 0 [ ask one-of other links [ die ] ] ]
  set trace lput "|" trace
  tick
end"#,
        &[
            23, 18, 12, 96, 92, 53, 33, 90, 26, 54, 44, 25, 46, 38, 47, 25, 50, 52, 27, 55, 72, 70,
            98, 14, 29, -1, 97, 44, 35, 99, 50, 72, 74, 66, 71, 64, 76, 52, 59, 63, 72, 7, 4, 30,
            -1, 33, 62, 56, 14, 8, 89, 11, 84, 48, 47, 82, 30, 50, 3, 36, -1,
        ],
    ),
    (
        "a5-link-set",
        r#"globals [ trace ]
breed [ bugs bug ]
breed [ birds bird ]
turtles-own [ energy ]
to setup ca crt 8 ask turtles [ create-links-with other turtles ] reset-ticks set trace [] end
to go
  ask (link-set links) [ set trace lput random 100 trace if random 4 = 0 [ ask one-of other links [ die ] ] ]
  set trace lput "|" trace
  tick
end"#,
        &[
            23, 18, 12, 96, 92, 53, 33, 90, 26, 54, 44, 25, 46, 38, 47, 25, 50, 52, 27, 55, 72, 70,
            98, 14, 29, -1, 97, 44, 35, 99, 50, 72, 74, 66, 71, 64, 76, 52, 59, 63, 72, 7, 4, 30,
            -1, 33, 62, 56, 14, 8, 89, 11, 84, 48, 47, 82, 30, 50, 3, 36, -1,
        ],
    ),
];

#[test]
fn deaths_during_an_ask_draw_as_netlogo_does() {
    let wrong: Vec<String> = CASES
        .iter()
        .filter_map(|(name, code, want)| {
            let got = trace(code);
            let at = got.iter().zip(want.iter()).position(|(a, b)| a != b);
            (got.as_slice() != *want).then(|| {
                format!(
                    "{name}: first difference at item {}: {:?} where NetLogo has {:?}",
                    at.unwrap_or(got.len().min(want.len())),
                    at.map(|i| got[i]),
                    at.map(|i| want[i])
                )
            })
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
