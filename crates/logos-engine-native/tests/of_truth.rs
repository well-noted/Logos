//! `[ r inputs ] of t` as a condition, with `t` a local and `r` a reporter procedure, made in
//! machine code for the turtle or link in the local: every answer (the value, or the error's
//! text) and the world after it are the ones a model with no machine code gives. Each ask is
//! made 60 times in one process, waiting for the compiling thread after each, so the first
//! asks run closures and the rest machine code once it is made. The targets take in living,
//! dead and renamed links, turtles, `nobody`, agentsets and other values; the reporters true
//! or false, other values, errors, a reporter that kills its own agent, one that draws a
//! random number, and conditions in `if`, `ifelse`, `while`, `and`, `or`, `not` and `with`.

#![cfg(feature = "jit")]

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ gone gone-link renamed ]
breed [ dots dot ]
directed-link-breed [ arrows arrow ]
undirected-link-breed [ bonds bond ]
turtles-own [ act ]
links-own [ weight ]
to setup
  clear-all
  create-dots 6 [ setxy random-xcor random-ycor set act random-float 1 ]
  ask dot 0 [ create-bonds-with other dots with [ who < 4 ] ]
  ask dot 4 [ create-arrow-to dot 5 create-arrow-to dot 1 ]
  ask links [ set weight random-float 2 - 1 ]
  set gone dot 3
  set gone-link bond 0 2
  ask gone-link [ die ]
  set renamed arrow 4 1
  ask renamed [ set breed bonds ]
end
to-report link-xcor report ([ xcor ] of end1 + [ xcor ] of end2) / 2 end
to-report x-within? [ x ] report abs (link-xcor - x) <= abs (link-length / 2 * sin link-heading) end
to-report heavy? [ w ] report weight > w end
to-report odd [ w ] report weight + w end
to-report broken? [ w ] report weight / (w - w) > 0 end
to-report dies? [ w ] die report true end
to-report lucky? [ w ] report random-float 1 < w end
to-report active? [ a ] report act > a end
to-report busy? [ a ] report count my-links > a end
to-report t1 [ l x ] if [ x-within? x ] of l [ report 1 ] report 0 end
to-report t2 [ l x ] if not [ heavy? x ] of l [ report 1 ] report 2 end
to-report t3 [ l x ] report ifelse-value [ heavy? x ] of l and [ x-within? x ] of l [ 1 ] [ 2 ] end
to-report t4 [ l x ] ifelse [ heavy? x ] of l or [ x-within? 0 ] of l [ report "yes" ] [ report "no" ] end
to-report t5 [ l x ] if [ odd x ] of l [ report 1 ] report 0 end
to-report t6 [ l x ] if [ broken? x ] of l [ report 1 ] report 0 end
to-report t7 [ l x ] if [ dies? x ] of l [ report count links ] report 0 end
to-report t8 [ l x ] let n 0 while [ lucky? x ] of l [ set n n + 1 if n > 20 [ report n ] ] report n end
to-report t9 [ l x ] report count links with [ [ heavy? x ] of l ] end
to-report t10 [ l x ] if [ active? x ] of l [ report 1 ] report 0 end
to-report t11 [ l x ] if [ busy? x ] of l and [ active? x / 2 ] of l [ report 1 ] report 0 end
to-report t13 [ l x ] let m 2 if [ x-within? x * m ] of l [ report m ] report 0 end
to-report t14 [ l x ] let m [ tan (90 - link-heading) ] of l if [ x-within? x ] of l [ report m ] report 0 end
to-report t15 [ l x ] let m [ weight ] of l if [ x-within? x ] of l [ report m ] report 0 end
to-report t16 [ l x ] let y [ link-xcor ] of l + x if not [ x-within? y ] of l [ report 1 ] report 0 end
to-report t12 [ l x ] let m [ tan (90 - link-heading) ] of l if [ x-within? x * m ] of l [ report m ] report 0 end
"#;

#[test]
fn of_a_local_as_a_condition_answers_the_same_in_machine_code() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut m = blank(CODE);
    m.set_jit(true).unwrap();
    let targets = [
        "bond 0 1",
        "bond 0 2",
        "arrow 4 5",
        "gone-link",
        "renamed",
        "bond 1 4",
        "dot 1",
        "dot 4",
        "gone",
        "nobody",
        "links",
        "0",
    ];
    let reporters = [
        "t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9", "t10", "t11", "t12", "t13", "t14",
        "t15", "t16",
    ];
    let shown = |r: Result<Value, _>| match r {
        Ok(Value::Number(x)) => format!("number {:x}", x.to_bits()),
        Ok(v) => format!("value {v:?}"),
        Err(e) => format!("error {e}"),
    };
    let mut asks: Vec<String> = Vec::new();
    for r in reporters {
        for t in targets {
            for x in ["0.3", "-0.2", "0"] {
                asks.push(format!("{r} {t} {x}"));
            }
        }
    }
    let asked = |m: &mut logos_engine_native::Model, ask: &str| {
        m.run("random-seed 11 setup").unwrap();
        let answer = shown(m.report(ask));
        let after = shown(m.report("(list count links count turtles random 1000)"));
        format!("{answer} {after}")
    };
    let mut plain = blank(CODE);
    plain.set_jit(false).unwrap();
    let mut differ = Vec::new();
    for ask in &asks {
        let expected = asked(&mut plain, ask);
        for round in 0..60 {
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
