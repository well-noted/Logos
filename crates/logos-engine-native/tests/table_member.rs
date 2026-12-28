//! `table:get-or-default`, `table:has-key?`, `table:put`, `member?` and `empty?` give the same
//! answers and the same errors, with their inputs worked out in the same order, on every engine
//! the suite runs (closures, the JIT at once and after warming up, no JIT, the tree):
//!
//! - a table's default is worked out only when the key isn't in the table, and a table input
//!   that isn't a table fails before the key is worked out;
//! - `table:put` works out the key and the value before it checks the key;
//! - `member?` works out the list before the value, and finds the value by `=`; a string or an
//!   agentset is searched as before;
//! - `empty?` of a list or a string, and the same error for anything else.

mod common;

use std::sync::{Arc, OnceLock};

use logos_engine_native::{Interface, Model, Topology};
use logos_syntax::Language;

/// A model with this code, its language having the extensions' primitives, in the blank
/// model's world.
fn blank(code: &str) -> Model {
    static LANGUAGE: OnceLock<Arc<Language>> = OnceLock::new();
    let language = LANGUAGE.get_or_init(|| {
        Arc::new(
            Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap(),
        )
    });
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    Model::new(
        language.clone(),
        &[code],
        &Interface::default(),
        topology,
        0,
    )
    .unwrap_or_else(|e| panic!("the code doesn't compile: {e}\n{code}"))
}

const CODE: &str = r#"extensions [ table ]
globals [ t n busy ]
turtles-own [ tl ]
to-report bump set n n + 1 report n end

to-report tm-table
  set t table:make
  table:put t 1 "a"
  table:put t (1 * 10000 + 2) [ "C" "D" ]
  table:put t "k" true
  table:put t [1 2] 5
  let x 1 let k 10002
  report (list (table:get-or-default t x "none") (table:get-or-default t k "none") (table:get-or-default t 3 "none")
    (table:get-or-default t "k" 0) (table:get-or-default t [1 2] 0) (table:get-or-default t (list 1 2) 0)
    (table:has-key? t 1) (table:has-key? t 2) (table:has-key? t (list 1 2)) (table:get-or-default t 0 "zero")
    (table:get-or-default t turtles "agentset") (table:length t))
end
to-report tm-lazy
  set t table:make
  table:put t 1 "a"
  set n 0
  let a table:get-or-default t 1 bump
  let b table:get-or-default t 3 bump
  table:put t 1 "b"
  report (list a b n table:get t 1 table:length t)
end
to-report tm-errors
  set t table:make
  set n 0
  let out []
  let five 5 let s "x"
  carefully [ table:put t nobody bump ] [ set out lput (list n error-message) out ]
  carefully [ table:put five bump 1 ] [ set out lput (list n error-message) out ]
  carefully [ let x table:get-or-default five bump 1 ] [ set out lput (list n error-message) out ]
  carefully [ let x table:has-key? s bump ] [ set out lput (list n error-message) out ]
  carefully [ table:put t (list 1 nobody) 1 ] [ set out lput (list n error-message) out ]
  report (list table:length t out)
end
to-report tm-member
  set busy (list (list 3 10002) 7)
  let a [1 2 3] let x 2 let j 3 let key 10002
  let pairs (list 7 [7] [3 10002 1] "3")
  let r1 (list (member? 2 [1 2 3]) (member? x a) (member? 5 a) (member? "b" "abc") (member? [1 2] (list [1] [1 2]))
    (member? (list j key) busy) (member? 7 busy) (member? 3 busy) (member? "1" a)
    (member? (list j) busy) (member? (list 7) pairs) (member? (list j key 1) pairs) (member? (list key j) pairs)
    (member? 3 pairs) (member? 3 (list "3" [3] 3)))
  set n 0
  let r2 member? bump (list bump)
  let n2 n
  set n 0
  let r3 member? bump (list 1 2)
  let n3 n
  set busy [1 2]
  set n 0
  let r4 member? bump busy
  report (list r1 r2 n2 r3 n3 r4 n)
end
to-report tm-member-errors
  clear-turtles
  create-turtles 2
  set n 0
  let out []
  let five 5 let s "abc" let nb nobody
  carefully [ let x member? 1 s ] [ set out lput error-message out ]
  carefully [ let x member? bump five ] [ set out lput error-message out ]
  carefully [ let x member? nb turtles ] [ set out lput error-message out ]
  carefully [ let x member? (list 1 five) five ] [ set out lput error-message out ]
  report (list n (member? turtle 0 turtles) (member? turtle 1 (turtle-set turtle 0)) out)
end
to-report tm-empty
  let a [] let b [1] let s "" let lst (list [] [2])
  set busy []
  report (list (empty? []) (empty? a) (empty? b) (empty? s) (empty? "x") (empty? item 0 lst) (empty? item 1 lst)
    (empty? but-first b) (empty? busy))
end
to-report tm-empty-errors
  let five 5 let nb nobody
  let out []
  carefully [ let x empty? five ] [ set out lput error-message out ]
  carefully [ let x empty? nb ] [ set out lput error-message out ]
  report out
end
to-report tm-turtles
  clear-turtles
  set t table:make
  create-turtles 3 [ set tl n-values who [ i -> i ] ]
  ask turtles [ table:put t who tl ]
  report (list ([ member? 1 tl ] of turtle 2) ([ empty? tl ] of turtle 0) (table:get-or-default t 2 "none")
    ([ table:get-or-default t who "none" ] of turtle 1) ([ table:has-key? t (who + 5) ] of turtle 0))
end"#;

/// More rounds than the JIT's default number of runs before it compiles a body (32).
const ROUNDS: usize = 40;

fn yes(m: &mut Model, test: &str) -> bool {
    matches!(
        m.report(test),
        Ok(logos_engine_native::Value::Boolean(true))
    )
}

#[test]
fn tables_and_members_keep_their_answers_and_errors() {
    let mut m = blank(CODE);
    let errors = |m: &mut Model| {
        ["tm-errors", "tm-member-errors", "tm-empty-errors"]
            .map(|r| format!("{:?}", m.report(r).unwrap()))
    };
    let first = errors(&mut m);
    for round in 0..ROUNDS {
        let check = |m: &mut Model, test: &str| {
            if !yes(m, test) {
                let got = test.split(" = ").next().map(|lhs| m.report(lhs));
                panic!("round {round}: {test}: got {got:?}");
            }
        };
        check(
            &mut m,
            "tm-table = (list \"a\" [\"C\" \"D\"] \"none\" true 5 5 true false true \"zero\" \"agentset\" 4)",
        );
        check(&mut m, "tm-lazy = [\"a\" 1 1 \"b\" 1]");
        check(
            &mut m,
            "tm-member = (list [true true false true true true true false false false true true false false true] false 2 true 1 true 1)",
        );
        check(
            &mut m,
            "tm-empty = [true true false true false true false true true]",
        );
        check(&mut m, "tm-turtles = (list true true [0 1] [0] false)");

        // The errors, with what was worked out before them, the same every round.
        check(
            &mut m,
            "first tm-errors = 0 and map first last tm-errors = [1 1 1 1 1]",
        );
        check(
            &mut m,
            "but-last tm-member-errors = [1 true false] and length last tm-member-errors = 4",
        );
        check(&mut m, "length tm-empty-errors = 2");
        assert_eq!(errors(&mut m), first, "round {round}: the errors changed");
    }
    // For `every_engine_agrees`, which compares the texts across engines.
    println!("ERRORS {first:?}");
    let [table, member, empty] = &first;
    for text in ["not a valid table key", "table"] {
        assert!(table.contains(text), "{text} in {table}");
    }
    assert!(member.to_lowercase().contains("member?"), "{member}");
    assert!(empty.to_lowercase().contains("empty?"), "{empty}");
}

/// The test above again in child processes, one per engine, as an engine's settings are fixed
/// for a process.
#[test]
fn every_engine_agrees() {
    let exe = std::env::current_exe().unwrap();
    let mut engines: Vec<(&str, Vec<(&str, &str)>)> = vec![
        ("tree", vec![("LOGOS_NATIVE_CLOSURES", "0")]),
        (
            "closures",
            vec![("LOGOS_NATIVE_CLOSURES", "1"), ("LOGOS_JIT", "0")],
        ),
    ];
    if cfg!(feature = "jit") {
        engines.push((
            "machine code at once",
            vec![
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "0"),
                ("LOGOS_JIT_SYNC", "1"),
            ],
        ));
        engines.push((
            "machine code after warming up",
            vec![
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "2"),
                ("LOGOS_JIT_SYNC", "1"),
            ],
        ));
    }
    let test = "tables_and_members_keep_their_answers_and_errors";
    let mut outputs = Vec::new();
    for (name, env) in engines {
        let mut command = std::process::Command::new(&exe);
        command.args(["--exact", test, "--test-threads", "1", "--nocapture"]);
        for var in [
            "LOGOS_JIT",
            "LOGOS_NATIVE_CLOSURES",
            "LOGOS_JIT_WARM",
            "LOGOS_JIT_SYNC",
        ] {
            command.env_remove(var);
        }
        let ran = command.envs(env.iter().copied()).output().unwrap();
        let out = String::from_utf8_lossy(&ran.stdout).into_owned();
        assert!(
            ran.status.success() && out.contains("1 passed"),
            "{name}: {out} {}",
            String::from_utf8_lossy(&ran.stderr)
        );
        // The test's own output can follow libtest's "test ... " on the same line.
        let errors = out
            .lines()
            .find_map(|l| l.find("ERRORS ").map(|at| l[at..].to_owned()));
        outputs.push((name, errors));
    }
    let (first, want) = &outputs[0];
    assert!(want.is_some(), "no errors printed on {first}");
    for (name, got) in &outputs[1..] {
        assert_eq!(
            got, want,
            "the errors on {name} differ from those on {first}"
        );
    }
}
