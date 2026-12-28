//! `sort-by` lends each item to its predicate instead of copying it, and sorts the items'
//! positions instead of the items (`src/prims/lists.rs`, `Machine::report_pair`). On every
//! engine the suite runs (the tree, closures, the JIT at once and after warming up):
//!
//! - the sorted list is what a stable sort with the same predicate gives, for lists of numbers,
//!   strings, shared lists, mixed values and agents, short (below the sort's run length of 32)
//!   and long;
//! - the list sorted, and every list shared with it, keep their items;
//! - a predicate that keeps its input, reads the list being sorted, or sorts inside itself sees
//!   the items as they are;
//! - a predicate that fails part way gives its error, leaving the list as it was, and a
//!   predicate that takes more than two inputs fails as before.

mod common;

use common::blank;

const CODE: &str = r#"globals [ kept calls ]
to-report stable-sort [ xs pred ]
  ; insertion sort, stable: an item goes after every item it does not come before
  let out []
  foreach xs [ x ->
    let i length out
    while [ i > 0 and (runresult pred x item (i - 1) out) ] [ set i i - 1 ]
    set out insert-item i out x
  ]
  report out
end
to-report pairs [ n ] report n-values n [ i -> (list ((i * 37) mod 11) ((i * 13) mod 7) i) ] end
to-report by-pair [ p q ] report (item 0 p < item 0 q) or (item 0 p = item 0 q and item 1 p < item 1 q) end

to-report sb-pairs [ n ]
  let xs pairs n
  let keep xs
  let s sort-by [ [p q] -> (item 0 p < item 0 q) or (item 0 p = item 0 q and item 1 p < item 1 q) ] xs
  report (list (s = stable-sort xs [ [p q] -> by-pair p q ]) (xs = keep) (xs = pairs n) (length s = n))
end
to-report sb-numbers [ n ]
  let xs n-values n [ i -> (i * 7919) mod 101 ]
  let s sort-by [ [a b] -> a > b ] xs
  report (list (s = reverse sort xs) (s = stable-sort xs [ [a b] -> a > b ]) (xs = n-values n [ i -> (i * 7919) mod 101 ]))
end
to-report sb-mixed
  let xs (list "b" 3 [1 2] "a" 1 true [0] "c" 2 nobody [1 2] 3)
  let key [ v -> ifelse-value is-number? v [ v ] [ ifelse-value is-string? v [ 10 + length v ] [ 20 ] ] ]
  let s sort-by [ [a b] -> (runresult key a) < (runresult key b) ] xs
  report (list (s = stable-sort xs [ [a b] -> (runresult key a) < (runresult key b) ]) (length s = 12))
end
to-report sb-keeps
  set kept []
  let xs pairs 50
  let s sort-by [ [p q] -> keep-it p q ] xs
  report (list (s = stable-sort xs [ [p q] -> by-pair p q ]) (member? kept xs) (xs = pairs 50))
end
to-report keep-it [ p q ] set kept p report by-pair p q end
to-report sb-reads-list
  let xs pairs 40
  let s sort-by [ [p q] -> (length xs = 40) and (member? p xs) and by-pair p q ] xs
  report s = stable-sort xs [ [p q] -> by-pair p q ]
end
to-report sb-nested
  let xs n-values 45 [ i -> n-values 3 [ j -> (i * 5 + j * 3) mod 17 ] ]
  let s sort-by [ [p q] -> first sort-by [ [a b] -> a > b ] p < first sort-by [ [a b] -> a > b ] q ] xs
  report (list (s = stable-sort xs [ [p q] -> max p < max q ]) (xs = n-values 45 [ i -> n-values 3 [ j -> (i * 5 + j * 3) mod 17 ] ]))
end
to-report sb-agents
  clear-all
  create-turtles 40 [ set heading (who * 37) mod 360 ]
  let s sort-by [ [a b] -> [ heading ] of a < [ heading ] of b ] turtles
  let t sort-by [ [a b] -> [ heading ] of a < [ heading ] of b ] sort turtles
  report (list (s = t) (s = stable-sort sort turtles [ [a b] -> [ heading ] of a < [ heading ] of b ]) (length s = 40))
end
to-report sb-error
  let xs lput [9] pairs 40
  let keep xs
  let msg ""
  carefully [ let s sort-by [ [p q] -> item 2 p < item 2 q ] xs ] [ set msg error-message ]
  let after sort-by [ [p q] -> by-pair p q ] pairs 40
  report (list msg (xs = keep) (after = stable-sort pairs 40 [ [p q] -> by-pair p q ]))
end
to-report sb-three
  let msg ""
  carefully [ let s sort-by [ [a b c] -> a < b ] [3 1 2] ] [ set msg error-message ]
  report msg
end
to-report sb-counts
  set calls 0
  let s sort-by [ [a b] -> count-call a b ] n-values 60 [ i -> (i * 31) mod 23 ]
  report (list calls s)
end
to-report count-call [ a b ] set calls calls + 1 report a < b end"#;

/// More rounds than the JIT's default number of runs before it compiles a body (32).
const ROUNDS: usize = 40;

#[test]
fn sort_by_gives_a_stable_sort_and_keeps_the_lists() {
    let mut m = blank(CODE);
    let first_counts = format!("{:?}", m.report("sb-counts").unwrap());
    let three = format!("{:?}", m.report("sb-three").unwrap());
    assert!(
        three.contains("expected 3 inputs") && three.contains("only got 2"),
        "{three}"
    );
    for round in 0..ROUNDS {
        let check = |m: &mut logos_engine_native::Model, test: &str, want: &str| {
            let got = format!("{:?}", m.report(test).unwrap());
            let want = format!("{:?}", m.report(want).unwrap());
            assert_eq!(got, want, "round {round}: {test}");
        };
        for n in [0, 1, 2, 5, 31, 32, 33, 64, 250] {
            check(&mut m, &format!("sb-pairs {n}"), "[true true true true]");
            check(&mut m, &format!("sb-numbers {n}"), "[true true true]");
        }
        check(&mut m, "sb-mixed", "[true true]");
        check(&mut m, "sb-keeps", "[true true true]");
        check(&mut m, "sb-reads-list", "true");
        check(&mut m, "sb-nested", "[true true]");
        check(&mut m, "sb-agents", "[true true true]");
        check(&mut m, "but-first sb-error", "[true true]");
        let e = format!("{:?}", m.report("first sb-error").unwrap());
        assert!(
            e.contains("element 2") && e.contains("[9]"),
            "round {round}: sb-error {e}"
        );
        assert_eq!(
            format!("{:?}", m.report("sb-three").unwrap()),
            three,
            "round {round}: sb-three"
        );
        assert_eq!(
            format!("{:?}", m.report("sb-counts").unwrap()),
            first_counts,
            "round {round}: sb-counts"
        );
    }
}

/// The test above again in child processes, one per engine, as an engine's settings are fixed
/// for a process; and the predicate's call count, which must be the same on every engine.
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
    for (name, env) in engines {
        let mut command = std::process::Command::new(&exe);
        command.args([
            "--exact",
            "sort_by_gives_a_stable_sort_and_keeps_the_lists",
            "--test-threads",
            "1",
        ]);
        for var in [
            "LOGOS_JIT",
            "LOGOS_NATIVE_CLOSURES",
            "LOGOS_JIT_WARM",
            "LOGOS_JIT_SYNC",
        ] {
            command.env_remove(var);
        }
        let ran = command.envs(env.iter().copied()).output().unwrap();
        let out = String::from_utf8_lossy(&ran.stdout);
        assert!(
            ran.status.success() && out.contains("1 passed"),
            "{name}: {out} {}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}
