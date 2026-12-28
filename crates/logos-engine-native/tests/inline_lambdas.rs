//! Anonymous procedures written in place as the input of `foreach`, `map`, `filter`,
//! `reduce`, `sort-by` and `n-values` run in the slots of the procedure they are written in
//! (`src/closure/inline.rs`): the results, the random numbers drawn and the error messages are
//! the same as when each call makes the anonymous procedure and a frame for it
//! (`LOGOS_INLINE_LAMBDAS=0`), as the tree, as closures and as machine code. The cases:
//! recursion inside the loop, loops nested three deep setting the locals of the levels around
//! them, loops side by side, `stop` and `report` inside the loop, too few and too many inputs,
//! errors inside the loop (and inside an `ask` in it), `ask` setting a local of the procedure
//! for each item (Color Fractions), a procedure without locals called directly by machine
//! code, anonymous procedures that are stored, passed or reported (whose procedures keep their
//! frames), and parallel mode; for the reporters, ones reading the procedure's locals and
//! inputs, drawing random numbers (`sort-by` on an agentset shuffles first), nested in a loop
//! and in each other, recursion inside `map`, each primitive's errors, a `map` that reads only
//! its own inputs beside them, and `reduce sentence` (which keeps its frames).
//!
//! Which way a model runs is fixed for a process by its environment, so the test runs itself
//! again as a child process for each way and compares what they write (as
//! `tests/sort_by_modes.rs` does).

mod common;

use common::{blank, with_big_stack};
use logos_engine_native::{Model, Parallel, ParallelMode, Value};

const CODE: &str = r#"globals [ out saved ]
patches-own [ v ]

to-report rec [ d ]
  let s 0
  foreach range 3 [ i ->
    if d > 0 [ set s s + rec (d - 1) ]
    set s s + i
  ]
  report s
end

to-report nest
  let total 0
  let trail []
  foreach [ 1 2 3 ] [ a ->
    let here a * 10
    foreach [ 4 5 ] [ b ->
      foreach [ 7 ] [ c ->
        set total total + a * b * c
        set here here + 1
        set trail lput (list a b c here) trail
      ]
    ]
    set trail lput here trail
  ]
  foreach [ 100 200 ] [ z -> let twice z * 2 set total total + twice / 2 ]
  report (list total trail)
end

to-report first-over [ xs limit ]
  foreach xs [ x -> if x > limit [ report x ] ]
  report -1
end

to stop-early
  set out []
  foreach [ 1 2 3 4 ] [ x -> if x = 3 [ stop ] set out lput x out ]
  set out lput "never" out
end

to-report stopped
  stop-early
  report out
end

to-report err-div
  let n 5
  let msg ""
  carefully [ foreach [ 1 0 ] [ x -> set n n / x ] ] [ set msg error-message ]
  report (list n msg)
end

to-report arity
  let msg ""
  carefully [ foreach [ 1 2 ] [ [ a b ] -> set msg "ran" ] ] [ set msg error-message ]
  let empty "none"
  foreach [] [ [ a b ] -> set empty "ran" ]
  let s 0
  (foreach [ 1 2 ] [ 3 4 ] [ a -> set s s + a ])
  report (list msg empty s)
end

to-report err-item
  random-seed 7
  let acc []
  let msg ""
  carefully [
    foreach [ 1 2 3 ] [ x ->
      set acc lput random 100 acc
      ask patch 0 0 [ if x = 2 [ set v item (x + 3) [ 1 2 ] ] ]
    ]
  ] [ set msg error-message ]
  report (list acc msg random 1000)
end

to-report frac
  let n 3
  foreach sort patches with [ pycor = 0 and pxcor >= 0 and pxcor < 6 ] [ p ->
    ask p [
      set v floor (n / 7)
      set n 10 * remainder n 7
    ]
  ]
  report (list n map [ p -> [ v ] of p ] sort patches with [ pycor = 0 and pxcor >= 0 and pxcor < 6 ])
end

to-report quiet-loop
  foreach [ 1 2 ] [ x -> set out 7 ]
  report 1
end

to-report caller [ y ]
  let w y + quiet-loop
  let z (word y)
  report (list w z)
end

to-report apply-to0 [ f ]
  report runresult f
end

to-report apply-to [ f x ]
  report (runresult f x)
end

to-report escape
  let fs []
  foreach [ 1 2 3 ] [ x -> set fs lput [ -> x ] fs ]
  report map [ f -> apply-to0 f ] fs
end

to-report escape-var [ xs ]
  let n 10
  let g [ x -> x + n ]
  let s 0
  foreach xs [ x -> set s s + apply-to g x ]
  report s
end

to store
  set saved [ x -> x * 2 ]
end

to-report use-saved
  store
  let s 0
  foreach [ 1 2 ] [ x -> set s s + apply-to saved x ]
  report s
end

to-report maker [ k ]
  report [ x -> x + k ]
end

to-report use-maker
  let s 0
  foreach [ 1 2 ] [ x -> set s s + apply-to (maker x) 10 ]
  report s
end

to-report draws
  random-seed 3
  let acc []
  foreach n-values 5 [ i -> i ] [ x ->
    let r random 10
    foreach [ 1 2 ] [ y -> set acc lput (r * y + random 3) acc ]
  ]
  report (list acc random 1000)
end

to-report reps [ k ]
  let doubled map [ x -> x * k ] [ 1 2 3 ]
  let kept filter [ x -> x > k ] [ 1 2 3 4 ]
  let summed reduce [ [ a b ] -> a + b * k ] [ 1 2 3 ]
  let sorted sort-by [ [ a b ] -> (a mod k) < (b mod k) ] [ 5 3 8 1 4 ]
  let made n-values 4 [ i -> i * k ]
  let pairs (map [ [ a b ] -> a * b + k ] [ 1 2 ] [ 3 4 ])
  let dashes n-values 2 [ "-" ]
  report (list doubled kept summed sorted made pairs dashes)
end

to-report rand-reps
  random-seed 5
  let k 3
  let a map [ x -> x + random k ] [ 10 20 30 ]
  let b sort-by [ [ p q ] -> random 2 = 0 ] [ 1 2 3 4 5 6 ]
  let c filter [ x -> random 3 < k - 1 ] [ 1 2 3 4 5 6 ]
  let d sort-by [ [ p q ] -> [ pxcor ] of p < [ pxcor ] of q + k * 0 ] patches with [ pycor = 0 and pxcor < 3 and pxcor > -3 ]
  report (list a b c map [ p -> [ pxcor ] of p ] d random 1000)
end

to-report instances [ x lst ]
  report reduce [ [ a b ] -> a + ifelse-value b = x [ 1 ] [ 0 ] ] fput 0 lst
end

;; Counting with reduce: every way to write it, items and a total of each kind, one that isn't
;; a number, one too large, and one where the other side changes with the total.
to-report tallies [ lst ]
  let two 2
  set saved "b"
  let who-lives nobody
  let mixed-list (sentence lst "b" (list lst) nobody true (list patch 0 0 patch 0 0))
  let r (list
    reduce [ [ a b ] -> a + ifelse-value b = two [ 1 ] [ 0 ] ] fput 0 mixed-list
    reduce [ [ a b ] -> a + ifelse-value two = b [ 0.1 ] [ 0.7 ] ] fput 0.3 mixed-list
    reduce [ [ a b ] -> a + ifelse-value b != saved [ 1 ] [ -3 ] ] fput 5 mixed-list
    reduce [ [ a b ] -> a + ifelse-value b = who-lives [ 1 ] [ 0 ] ] fput 0 mixed-list
    reduce [ [ a b ] -> a + ifelse-value b = lst [ 1 ] [ 0 ] ] fput 0 mixed-list
    reduce [ [ a b ] -> a + ifelse-value b = true [ 1 ] [ 0 ] ] fput 0 mixed-list
    reduce [ [ a b ] -> a + ifelse-value b = a [ 1 ] [ 2 ] ] fput 0 lst
    reduce [ [ a b ] -> b + ifelse-value b = two [ 1 ] [ 2 ] ] fput 0 lst
    reduce [ [ a b ] -> a + ifelse-value b = two [ 1 ] [ 0 ] ] [ 7 ])
  carefully [ set r lput reduce [ [ a b ] -> a + ifelse-value b = two [ 1 ] [ 0 ] ] fput "z" lst r ]
    [ set r lput error-message r ]
  carefully [ set r lput reduce [ [ a b ] -> a + ifelse-value b = two [ 1e308 ] [ 1 ] ] fput 1e308 lst r ]
    [ set r lput error-message r ]
  ask patch 1 1 [ set r lput reduce [ [ a b ] -> a + ifelse-value b = self [ 1 ] [ 0 ] ] fput 0 (list patch 1 1 2 self) r ]
  report r
end

to-report normalize [ lst ]
  let total sum lst
  report map [ n -> n / total ] lst
end

to-report depth-sum [ d ]
  let base d * 10
  report sum map [ i -> base + i + ifelse-value d > 0 [ depth-sum (d - 1) ] [ 0 ] ] [ 0 1 ]
end

to-report rep-errors
  let msgs []
  carefully [ let r n-values 2 [ [ a b ] -> a ] ] [ set msgs lput error-message msgs ]
  carefully [ let r map [ x -> x / 0 ] [ 1 ] ] [ set msgs lput error-message msgs ]
  carefully [ let r filter [ x -> x ] [ 1 ] ] [ set msgs lput error-message msgs ]
  carefully [ let r reduce [ [ a b ] -> a + b ] [] ] [ set msgs lput error-message msgs ]
  carefully [ let r n-values -1 [ i -> i ] ] [ set msgs lput error-message msgs ]
  carefully [ let r (map [ [ a b ] -> a ] [ 1 2 ] [ 3 ]) ] [ set msgs lput error-message msgs ]
  carefully [ let r sort-by [ [ a b ] -> a ] [ 1 2 ] ] [ set msgs lput error-message msgs ]
  let five 5
  carefully [ let r map [ x -> x + length msgs ] five ] [ set msgs lput error-message msgs ]
  report msgs
end

to-report mixed [ k ]
  let acc []
  foreach [ 1 2 ] [ x -> set acc lput (map [ y -> x * y + k ] [ 1 2 ]) acc ]
  report (list acc (n-values 3 [ i -> filter [ j -> j < i + k ] [ 0 1 2 3 ] ]))
end

to-report fmt [ xs ]
  report reduce word map [ x -> (word x " ") ] xs
end

to-report flat [ xs ]
  let n 1
  report reduce sentence map [ x -> list x n ] xs
end
"#;

/// The reporters every way runs and writes, in order.
const REPORTERS: &[&str] = &[
    "rec 3",
    "nest",
    "first-over [ 1 5 9 ] 4",
    "first-over [ 1 2 ] 4",
    "stopped",
    "err-div",
    "arity",
    "err-item",
    "frac",
    "caller 5",
    "escape",
    "escape-var [ 1 2 ]",
    "use-saved",
    "use-maker",
    "draws",
    "reps 2",
    "rand-reps",
    "instances 2 [ 1 2 2 3 ]",
    "tallies [ 1 2 2 3 ]",
    "normalize [ 1 3 ]",
    "depth-sum 2",
    "rep-errors",
    "mixed 1",
    "fmt [ 1 2 ]",
    "flat [ 1 2 ]",
];

/// The procedures that run in slots, with their anonymous procedures in them.
const SLOTTED: &[&str] = &[
    "REC",
    "NEST",
    "FIRST-OVER",
    "ERR-DIV",
    "ARITY",
    "ERR-ITEM",
    "QUIET-LOOP",
    "USE-SAVED",
    "USE-MAKER",
    "DRAWS",
    "REPS",
    "RAND-REPS",
    "INSTANCES",
    "NORMALIZE",
    "DEPTH-SUM",
    "REP-ERRORS",
    "MIXED",
    "FMT",
];

/// The procedures whose anonymous procedures are kept, passed or reported, which keep their
/// frames.
const FRAMED: &[&str] = &["ESCAPE", "ESCAPE-VAR", "STORE", "MAKER", "FLAT"];

fn text(value: &Value, out: &mut String) {
    match value {
        Value::Number(n) => out.push_str(&format!("{n}#{:x} ", n.to_bits())),
        Value::List(items) => {
            out.push('[');
            items.iter().for_each(|v| text(v, out));
            out.push_str("] ");
        }
        other => out.push_str(&format!("{other:?} ")),
    }
}

/// Every reporter's value, or its error, each written as many times as it is run: more than
/// the JIT's default number of runs before it compiles a body (32).
fn run_all(m: &mut Model) -> String {
    let mut s = String::new();
    for round in 0..40 {
        for r in REPORTERS {
            s.push_str(&format!("{round} {r}: "));
            match m.report(r) {
                Ok(v) => text(&v, &mut s),
                Err(e) => s.push_str(&format!("error {e}")),
            }
            s.push('\n');
        }
    }
    s
}

/// Written by the child.
#[test]
fn child_writes_the_results() {
    let Some(path) = std::env::var_os("LOGOS_INLINE_OUT") else {
        return;
    };
    with_big_stack(move || {
        let mut m = blank(CODE);
        let s = run_all(&mut m);
        std::fs::write(path, s).unwrap();
    });
}

fn child(name: &str, env: &[(&str, &str)]) -> String {
    let out = std::env::temp_dir().join(format!("logos-inline-{}-{name}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "child_writes_the_results", "--test-threads", "1"])
        .env("LOGOS_INLINE_OUT", &out);
    for name in [
        "LOGOS_JIT",
        "LOGOS_NATIVE_CLOSURES",
        "LOGOS_JIT_WARM",
        "LOGOS_JIT_SYNC",
        "LOGOS_JIT_LEAST",
        "LOGOS_INLINE_LAMBDAS",
    ] {
        command.env_remove(name);
    }
    command.envs(env.iter().copied());
    let ran = command.output().unwrap();
    assert!(
        ran.status.success(),
        "the child {name} failed:\n{}\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let wrote = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("the child {name}: {e}"));
    let _ = std::fs::remove_file(&out);
    wrote
}

#[test]
fn inline_lambdas_give_the_same_in_every_mode() {
    let tree = child("tree", &[("LOGOS_NATIVE_CLOSURES", "0")]);
    assert!(tree.len() > 2000, "the tree wrote {tree}");
    let framed = child(
        "framed",
        &[
            ("LOGOS_NATIVE_CLOSURES", "1"),
            ("LOGOS_INLINE_LAMBDAS", "0"),
        ],
    );
    assert_eq!(framed, tree, "closures with frames against the tree");
    let inline = child("inline", &[("LOGOS_NATIVE_CLOSURES", "1")]);
    assert_eq!(inline, tree, "closures in slots against the tree");
    #[cfg(feature = "jit")]
    for (name, inline) in [("jit-inline", "1"), ("jit-framed", "0")] {
        let jit = child(
            name,
            &[
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "0"),
                ("LOGOS_JIT_SYNC", "1"),
                ("LOGOS_JIT_LEAST", "1"),
                ("LOGOS_INLINE_LAMBDAS", inline),
            ],
        );
        assert_eq!(jit, tree, "{name} against the tree");
    }
}

fn number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => *n,
        other => panic!("not a number: {other:?}"),
    }
}

fn shown(m: &mut Model, reporter: &str) -> String {
    let mut s = String::new();
    match m.report(reporter) {
        Ok(v) => text(&v, &mut s),
        Err(e) => panic!("{reporter}: {e}"),
    }
    s
}

fn shown_list(values: &[f64]) -> String {
    let mut s = String::from("[");
    for n in values {
        s.push_str(&format!("{n}#{:x} ", n.to_bits()));
    }
    s.push_str("] ");
    s
}

/// What NetLogo's semantics give, worked out by hand; and which procedures run in slots.
#[test]
fn inline_lambdas_give_netlogos_answers() {
    with_big_stack(|| {
        let mut m = blank(CODE);
        let program = m.program();
        let closures = program.procedures.iter().any(|p| p.closures.is_some());
        let inline = std::env::var_os("LOGOS_INLINE_LAMBDAS").is_none_or(|v| v != "0");
        for name in SLOTTED {
            let p = &program.procedures[program.procedure(name).unwrap()];
            assert_eq!(
                p.slotted.is_some(),
                closures && inline,
                "{name} runs in slots exactly when the closures and inlining are on"
            );
            if p.slotted.is_some() {
                assert!(
                    p.slotted_size > p.frame_size,
                    "{name} has slots for its loops"
                );
            }
        }
        for name in FRAMED {
            let p = &program.procedures[program.procedure(name).unwrap()];
            assert!(p.slotted.is_none(), "{name} keeps its frames");
        }
        for _ in 0..40 {
            assert_eq!(number(&m.report("rec 0").unwrap()), 3.0);
            assert_eq!(number(&m.report("rec 1").unwrap()), 12.0);
            assert_eq!(number(&m.report("rec 3").unwrap()), 120.0);
            assert_eq!(number(&m.report("first-over [ 1 5 9 ] 4").unwrap()), 5.0);
            assert_eq!(number(&m.report("first-over [ 1 2 ] 4").unwrap()), -1.0);
            assert_eq!(number(&m.report("escape-var [ 1 2 ]").unwrap()), 23.0);
            assert_eq!(number(&m.report("use-saved").unwrap()), 6.0);
            assert_eq!(number(&m.report("use-maker").unwrap()), 23.0);
            assert_eq!(shown(&mut m, "escape"), shown_list(&[1.0, 2.0, 3.0]));
            assert_eq!(shown(&mut m, "stopped"), shown_list(&[1.0, 2.0]));
            assert_eq!(
                shown(&mut m, "nest"),
                "[678#4085300000000000 [[1#3ff0000000000000 4#4010000000000000 7#401c000000000000 \
                 11#4026000000000000 ] [1#3ff0000000000000 5#4014000000000000 7#401c000000000000 \
                 12#4028000000000000 ] 12#4028000000000000 [2#4000000000000000 4#4010000000000000 \
                 7#401c000000000000 21#4035000000000000 ] [2#4000000000000000 5#4014000000000000 \
                 7#401c000000000000 22#4036000000000000 ] 22#4036000000000000 [3#4008000000000000 \
                 4#4010000000000000 7#401c000000000000 31#403f000000000000 ] [3#4008000000000000 \
                 5#4014000000000000 7#401c000000000000 32#4040000000000000 ] 32#4040000000000000 ] ] "
            );
            assert_eq!(
                shown(&mut m, "frac"),
                format!(
                    "[10#4024000000000000 {}] ",
                    shown_list(&[0.0, 4.0, 2.0, 8.0, 5.0, 7.0])
                )
            );
            assert_eq!(
                shown(&mut m, "err-div"),
                "[5#4014000000000000 String(\"Division by zero.\") ] "
            );
            assert_eq!(
                shown(&mut m, "arity"),
                "[String(\"anonymous procedure expected 2 inputs, but only got 1\") \
                 String(\"none\") 3#4008000000000000 ] "
            );
            assert_eq!(number(&m.report("instances 2 [ 1 2 2 3 ]").unwrap()), 2.0);
            assert_eq!(number(&m.report("depth-sum 2").unwrap()), 87.0);
            assert_eq!(
                shown(&mut m, "normalize [ 1 3 ]"),
                shown_list(&[0.25, 0.75])
            );
            assert_eq!(
                shown(&mut m, "flat [ 1 2 ]"),
                shown_list(&[1.0, 1.0, 2.0, 1.0])
            );
            assert_eq!(shown(&mut m, "fmt [ 1 2 ]"), "String(\"1 2 \") ");
            assert_eq!(
                shown(&mut m, "reps 2"),
                format!(
                    "[{}{}11#4026000000000000 {}{}{}[String(\"-\") String(\"-\") ] ] ",
                    shown_list(&[2.0, 4.0, 6.0]),
                    shown_list(&[3.0, 4.0]),
                    shown_list(&[8.0, 4.0, 5.0, 3.0, 1.0]),
                    shown_list(&[0.0, 2.0, 4.0, 6.0]),
                    shown_list(&[5.0, 10.0]),
                )
            );
            assert_eq!(
                shown(&mut m, "mixed 1"),
                format!(
                    "[[{}{}] [{}{}{}] ] ",
                    shown_list(&[2.0, 3.0]),
                    shown_list(&[3.0, 5.0]),
                    shown_list(&[0.0]),
                    shown_list(&[0.0, 1.0]),
                    shown_list(&[0.0, 1.0, 2.0]),
                )
            );
            assert_eq!(
                shown(&mut m, "caller 5"),
                "[6#4018000000000000 String(\"5\") ] "
            );
        }
    });
}

/// Parallel mode runs the tree and the frames: the same answers.
#[test]
fn inline_lambdas_in_parallel_mode() {
    with_big_stack(|| {
        let mut plain = blank(CODE);
        let mut parallel = blank(CODE);
        parallel
            .set_parallel(Some(Parallel {
                threads: 4,
                min_agents: 1,
                mode: ParallelMode::Exact,
            }))
            .unwrap();
        assert_eq!(run_all(&mut parallel), run_all(&mut plain));
    });
}
