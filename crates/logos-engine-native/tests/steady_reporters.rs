//! A reporter that only reads keeps what the reporters it calls gave until it ends
//! (`closure/steady.rs`): every answer (the value, or the error's text) and the random number
//! drawn after it are the ones the tree gives, which makes every call. The questions change what
//! a kept value is made of between one reporter and the next, ask it of one agent after another,
//! change a copy of a kept list in place, fail in a kept reporter and ask again, and call
//! reporters that look alike but draw, set, print or ask other agents, which are never kept.

mod common;

use common::blank;
use logos_engine_native::{Model, Value};

const CODE: &str = r#"globals [ parts scale calls ]
breed [ dogs dog ]
breed [ cats cat ]
turtles-own [ mine energy ]
to setup
  clear-all
  set parts [[0 0 1] [1 0 1] [0 1 0] [1 1 1]]
  set scale 2
  create-dogs 5 [ set mine n-values 4 [ random 4 ] set energy who ]
  create-cats 4 [ set mine n-values 3 [ random 4 ] set energy who * 2 ]
  reset-ticks
end

;; Steady, with a loop and no inputs: kept.
to-report part [ i ] report item i parts end
to-report pattern
  let p []
  foreach mine [ n -> set p sentence p part n ]
  report p
end
to-report weights report map [ x -> x * scale + energy ] pattern end
to-report top report max weights end
to-report broken
  let s 0
  foreach mine [ n -> set s s + item n [ 1 2 ] ]
  report s
end

;; Steady reporters that call them again and again.
to-report on-beats
  let c 0
  foreach range length pattern [ i -> if i mod 2 = 0 [ if item i pattern = 1 [ set c c + 1 ] ] ]
  report c
end
to-report density report sum pattern / length pattern end
to-report fitness
  let f 0
  ifelse is-dog? self [ set f on-beats + density ] [ set f density - top ]
  if f = 0 [ report 0 ]
  report f / sum pattern * 100 + top
end
to-report changed
  let a pattern
  set a replace-item 0 a 7
  set a lput 9 a
  let b pattern
  set b fput 8 b
  report (list a b pattern)
end
to-report nested
  let out []
  foreach pattern [ a -> foreach pattern [ b -> set out lput (a * 10 + b + length weights) out ] ]
  report out
end
to-report scaled [ k ] report (sum weights + sum weights) * k end
to-report often-broken
  let s 0
  foreach [ 1 2 3 ] [ i -> set s s + i * broken ]
  report s
end

;; Not steady: they draw, set, print, ask others or call themselves.
to-report drawn let s [] foreach [ 1 2 3 ] [ set s lput random 100 s ] report s end
to-report two-draws report (list drawn drawn) end
to-report counted set calls calls + 1 let s 0 foreach mine [ n -> set s s + n + calls ] report s end
to-report two-counts report (list counted counted) end
to-report of-others report (list pattern [ pattern ] of dog 0 pattern [ density ] of cat 6) end
to-report down [ n ] if n = 0 [ report pattern ] report down (n - 1) end
to-report moved
  let a density
  set mine lput 1 mine
  let b density
  set mine fput 3 mine
  report (list a b density)
end
to-report globals-moved
  let a scaled 1
  set scale scale + 1
  let b scaled 1
  set parts replace-item 1 parts [ 5 5 ]
  report (list a b scaled 1)
end
to-report shift-mine set mine but-first mine report 2 end

to-report a1 report [ fitness ] of turtles end
to-report a2 report [ changed ] of turtles end
to-report a3 report [ nested ] of turtles end
to-report a4 report [ scaled energy ] of turtles end
to-report a5 report [ often-broken ] of turtles end
to-report a6
  let out []
  foreach sort turtles [ t -> ask t [
    carefully [ set out lput often-broken out ] [ set out lput error-message out ]
    set mine [ 0 1 ]
    set out lput often-broken out
    set mine [ 1 1 0 ]
    set out lput often-broken out ] ]
  report out
end
to-report a7 report [ two-draws ] of turtles end
to-report a8 set calls 0 report (list [ two-counts ] of turtles calls) end
to-report a9 report [ of-others ] of turtles end
to-report a10 report [ down 3 ] of turtles end
to-report a11 report [ moved ] of turtles end
to-report a12 report [ globals-moved ] of turtles end
to-report a13 report [ (list scaled shift-mine scaled shift-mine fitness) ] of turtles with [ length mine > 3 ] end
to-report a14 report turtles with [ fitness > 60 ] end
to-report a15 report sort-on [ fitness ] turtles end
to-report a16
  let out []
  repeat 40 [ ask one-of turtles [ set out lput fitness out set mine lput (random 4) but-first mine ] ]
  report out
end
to-report a17
  ask-concurrent turtles [ set energy energy + density set mine fput 2 mine set energy energy + density ]
  report [ energy ] of turtles
end
to-report a18 ask turtles [ set mine [] ] report [ density ] of turtles end
to-report a19 report density end
"#;

fn shown(r: Result<Value, impl std::fmt::Display>) -> String {
    match r {
        Ok(v) => format!("value {v:?}"),
        Err(e) => format!("error {e}"),
    }
}

fn asked(m: &mut Model, ask: &str) -> String {
    m.run("random-seed 23 setup").unwrap();
    let answer = shown(m.report(ask));
    let after = shown(m.report("(list [ mine ] of turtles random 100000)"));
    format!("{answer} {after}")
}

#[cfg(feature = "jit")]
fn compare(m: &mut Model, rounds: usize, mut between: impl FnMut()) {
    let mut tree = blank(CODE);
    tree.set_jit(false).unwrap();
    let mut differ = Vec::new();
    for q in 1..=19 {
        let ask = format!("a{q}");
        let expected = asked(&mut tree, &ask);
        for round in 0..rounds {
            let got = asked(m, &ask);
            if got != expected {
                differ.push(format!("{ask}, ask {round}: {got} for {expected}"));
                break;
            }
            between();
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
}

#[cfg(feature = "jit")]
#[test]
fn a_kept_value_is_what_the_call_gives() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut m = blank(CODE);
    m.set_jit(true).unwrap();
    compare(&mut m, 50, jit_wait_idle);
}

/// What the reporters give, worked out by hand for one turtle, and which questions fail: two
/// models that both fail to start would agree.
#[test]
fn the_questions_ask_what_they_say() {
    let mut m = blank(CODE);
    m.run("random-seed 23 setup ask dog 0 [ set mine [ 1 2 ] set energy 0 ]")
        .unwrap();
    // Its pattern is 1 0 1 0 1 0, of which places 0, 2 and 4 are on the beat; three of six are 1.
    for (ask, expected) in [
        ("[ pattern ] of dog 0 = [ 1 0 1 0 1 0 ]", true),
        ("[ on-beats ] of dog 0 = 3", true),
        ("[ density ] of dog 0 = 0.5", true),
        ("[ fitness ] of dog 0 = 3.5 / 3 * 100 + 2", true),
        (
            "[ changed ] of dog 0 = [[ 7 0 1 0 1 0 9 ] [ 8 1 0 1 0 1 0 ] [ 1 0 1 0 1 0 ]]",
            true,
        ),
    ] {
        assert!(
            matches!(m.report(ask), Ok(Value::Boolean(b)) if b == expected),
            "{ask}: {}",
            shown(m.report(ask))
        );
    }
    for q in 1..=19 {
        let fails = matches!(q, 5 | 18 | 19);
        let answer = asked(&mut m, &format!("a{q}"));
        assert_eq!(answer.starts_with("error"), fails, "a{q}: {answer}");
    }
}
