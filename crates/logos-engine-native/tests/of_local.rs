//! `[ expr ] of t` with `t` a local, worked out in machine code for the turtle or link in
//! it: every answer (the number's bits, the value, or the error's text) is the one the
//! closure of `of` gives, in a model with no machine code. Each ask is made 100 times in one
//! process, waiting for the compiling thread after each, so the first asks run closures and
//! the rest machine code once it is made. The targets take in living, dead and wrong kinds
//! of agent, `nobody`, agentsets and other values; the reporters arithmetic, reads that
//! miss, a link's own reads, calls of link procedures, a nested `of`, `myself`,
//! comparisons, and a reporter that kills its own agent.

#![cfg(feature = "jit")]

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ gone gone-link ]
turtles-own [ act ]
links-own [ weight ]
to setup
  clear-all
  crt 5 [ setxy random-xcor random-ycor set heading random-float 360 set act random-float 1 ]
  ask turtle 1 [ set heading 180 ]
  ask turtle 2 [ set color [ 255 0 0 ] set act [ 1 2 ] ]
  ask turtle 4 [ setxy [ xcor ] of turtle 0 [ ycor ] of turtle 0 ]
  ask turtle 0 [ create-link-with turtle 3 create-link-with turtle 1 [ set weight 0.5 ] create-link-with turtle 4 ]
  ask turtle 1 [ create-link-with turtle 2 [ set weight [ 1 ] ] ]
  set gone turtle 3
  set gone-link link 0 3
  ask turtle 3 [ die ]
end
to-report link-xcor report ([ xcor ] of end1 + [ xcor ] of end2) / 2 end
to-report doom ask self [ die ] report 1 end
to-report slope [ t ] let v [ tan (90 - heading) ] of t report v end
to-report flat [ t ] let v [ 1 / (xcor - xcor) ] of t report v end
to-report hue [ t ] let v [ color ] of t report v end
to-report own [ t ] report [ act * 2 ] of t end
to-report upright? [ t ] report [ heading ] of t = 0 or [ heading ] of t = 180 end
to-report both [ t u ] report [ xcor ] of t + [ ycor * 2 ] of u end
to-report patchy [ t ] let v [ pxcor + xcor ] of t report v end
to-report lh [ t ] let v [ link-heading ] of t report v end
to-report lmid [ t ] report [ (link-xcor + 1) * 2 ] of t end
to-report lcall [ t ] report [ link-xcor ] of t - 1 end
to-report vert? [ t ] report [ link-heading ] of t = 0 or [ link-heading ] of t = 180 end
to-report wt [ t ] report [ weight ] of t + 1 end
to-report nested [ t ] report [ [ xcor ] of end1 * 3 ] of t end
to-report half [ t ] let h [ link-length / 2 ] of t report h end
to-report mine [ t ] report [ xcor - [ xcor ] of myself ] of t end
to-report dies [ t ] report [ xcor + doom ] of t end
"#;

#[test]
fn of_a_local_answers_the_same_in_machine_code() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut m = blank(CODE);
    m.set_jit(true).unwrap();
    let targets = [
        "turtle 0",
        "turtle 1",
        "turtle 2",
        "gone",
        "nobody",
        "5",
        "patch 0 0",
        "turtles",
        "link 0 1",
        "link 1 2",
        "link 0 4",
        "gone-link",
        "links",
        "\"t\"",
    ];
    let reporters = [
        "slope", "flat", "hue", "own", "upright?", "patchy", "lh", "lmid", "lcall", "vert?", "wt",
        "nested", "half",
    ];
    let shown = |r: Result<Value, _>| match r {
        Ok(Value::Number(x)) => format!("number {:x}", x.to_bits()),
        Ok(v) => format!("value {v:?}"),
        Err(e) => format!("error {e}"),
    };
    let mut asks: Vec<String> = Vec::new();
    for r in reporters {
        for t in targets {
            asks.push(format!("{r} {t}"));
        }
    }
    for t in targets {
        asks.push(format!("both turtle 0 {t}"));
        asks.push(format!("both {t} turtle 1"));
        asks.push(format!("[ mine {t} ] of turtle 0"));
        asks.push(format!("[ mine {t} ] of link 0 1"));
    }
    // A turtle that dies in the reporter: a fresh one each time.
    asks.push("dies one-of turtles with [ who > 4 ]".into());
    // An agentset's `of` shuffles, and `dies` makes turtles: each ask starts from the same
    // world and seed.
    let asked = |m: &mut logos_engine_native::Model, ask: &str| {
        m.run("random-seed 7 setup crt 1").unwrap();
        shown(m.report(ask))
    };
    // The answers of the closures, from a model with no machine code.
    let mut plain = blank(CODE);
    plain.set_jit(false).unwrap();
    let mut differ = Vec::new();
    for ask in &asks {
        let expected = asked(&mut plain, ask);
        for round in 0..100 {
            let got = asked(&mut m, ask);
            if got != expected {
                differ.push(format!("{ask}, ask {round}: {got} for {expected}"));
                break;
            }
            jit_wait_idle();
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
    let made = m.jit_report().expect("machine code is on");
    assert!(made.functions >= 10, "{} functions made", made.functions);
}
