//! `set L lput v L`, `set L fput v L`, `set L sentence L v` and `set L replace-item n L v` on a
//! local change the list in place when nothing else holds it (`closure.rs`, `List::push_last` and kin). Whatever else
//! holds the list (another local, a global, the caller's input, a list it is an item of) must
//! keep the old one, lists past 32 items must grow as before, and errors must come at the same
//! point with the same text, on every engine the suite runs (closures, the JIT at once, no JIT,
//! the tree). The procedures use no anonymous procedures, so their locals are in the slots.

mod common;

use common::blank;

const CODE: &str = r#"globals [ g n ]
to-report bump set n n + 1 report n end
to-report alias-local let a [1 2] let b a set a lput 3 a report (list a b) end
to-report alias-global let a [1 2] set g a set a lput 3 a report (list a g) end
to-report add-to [ xs ] set xs lput 9 xs report xs end
to-report keep-input let a [1 2] let b add-to a report (list a b) end
to-report keep-outer let outer (list [1 2]) let a item 0 outer set a lput 3 a report (list a outer) end
to-report grow let a [] repeat 40 [ set a lput bump a ] report a end
to-report grow-front let a [] repeat 5 [ set a fput bump a ] report a end
to-report lput-bad let a 5 set a lput bump a report a end
to-report counts let c [0 0 0 0] repeat 10 [ let k bump mod 4 set c replace-item k c (item k c + 1) ] report c end
to-report replace-alias let a [1 2 3] let b a set a replace-item 0 a 9 report (list a b) end
to-report replace-past let a [1 2 3] set a replace-item 5 a bump report a end
to-report replace-string let a "abc" set a replace-item 1 a "x" report a end
to-report replace-not-list let a 7 set a replace-item 0 a bump report a end
to-report caught let a 5 let msg "" carefully [ set a lput 1 a ] [ set msg error-message ] report (list a msg) end
to-report kprog let k 0 let L [] repeat 50 [ set k k + 1 set L lput (k * 2) L ] report L end
to-report kprog-fput let k 0 let L [] repeat 50 [ set k k + 1 set L fput k L ] report L end
to-report kprog-after let k 0 let L [] repeat 50 [ set L lput k L set k k + 1 ] report (list k L) end
to-report kprog-replace let k 0 let L [ 0 0 0 0 0 ] repeat 50 [ set k k + 1 set L replace-item (k mod 5) L (k * 3) ] report (list k L) end
to-report kprog-two let k 0 let j 100 let L [] let M [] repeat 45 [ set k k + 1 set j j - 1 set L lput (k + j) L set M fput (k - j) M ] report (list k j L M) end
to-report kprog-half let k 0 let L [] repeat 40 [ set k k + 0.5 set L lput (k * 3) L ] report (list k L) end
to-report kprog-call let k 0 let L [] repeat 40 [ set k k + 1 set L lput (note-k k) L ] report (list k L) end
to-report note-k [ x ] set n n + 1 report x * 10 end
to-report join-alias let a [1 2] let b a set a sentence a [3 4] set a sentence a 5 report (list a b) end
to-report join-global let a [1 2] set g a set a sentence a bump report (list a g) end
to-report join-other let a [1 2] let b [3 4] set a sentence a b set a sentence a b report (list a b) end
to-report join-first let a [] let b [3 4] set a sentence a b set a sentence a 5 report (list a b) end
to-report join-self let a [1 2] set a sentence a a set a sentence a a report a end
to-report join-item let outer (list [1 2]) let a item 0 outer set a sentence a [3] report (list a outer) end
to-report join-input let a [1 2] let b join-to a report (list a b) end
to-report join-to [ xs ] set xs sentence xs [8 9] report xs end
to-report join-reads let a [1 2] set a sentence a (length a) set a sentence a (list length a a) report a end
to-report join-number let a 5 set a sentence a bump set a sentence a [] report a end
to-report join-string let a "xy" set a sentence a "" set a sentence a nobody report a end
to-report join-fails let a [1 2] let msg "" carefully [ set a sentence a (item 9 a) ] [ set msg "failed" ] report (list a msg) end
to-report join-grow let a [] repeat 12 [ set a sentence a (list bump bump bump) ] report a end
to-report join-grow-kept let a [] let b [] repeat 12 [ set a sentence a (list bump bump bump) if n = 18 [ set b a ] ] report (list a b) end
to-report join-many report (list (sentence) (sentence 1) (sentence [] []) (sentence 1 [2 [3]] [] "x" bump) sentence bump bump) end"#;

/// More rounds than the JIT's default number of runs before it compiles a body (32).
const ROUNDS: usize = 40;

fn yes(m: &mut logos_engine_native::Model, test: &str) -> bool {
    matches!(
        m.report(test),
        Ok(logos_engine_native::Value::Boolean(true))
    )
}

fn error_of(m: &mut logos_engine_native::Model, reporter: &str) -> String {
    match m.report(reporter) {
        Err(e) => e.to_string(),
        Ok(v) => panic!("{reporter} gave {v:?}, expected an error"),
    }
}

#[test]
fn lists_changed_in_place_leave_every_other_holder_alone() {
    let mut m = blank(CODE);
    for round in 0..ROUNDS {
        let r = |what: &str| format!("round {round}: {what}");
        m.run("set n 0").unwrap();
        assert!(
            yes(&mut m, "alias-local = [[1 2 3] [1 2]]"),
            "{}",
            r("alias-local")
        );
        assert!(
            yes(&mut m, "alias-global = [[1 2 3] [1 2]] and g = [1 2]"),
            "{}",
            r("alias-global")
        );
        assert!(
            yes(&mut m, "keep-input = [[1 2] [1 2 9]]"),
            "{}",
            r("keep-input")
        );
        assert!(
            yes(&mut m, "keep-outer = [[1 2 3] [[1 2]]]"),
            "{}",
            r("keep-outer")
        );
        assert!(
            yes(&mut m, "grow = n-values 40 [ i -> i + 1 ]"),
            "{}",
            r("grow")
        );
        assert!(
            yes(&mut m, "grow-front = [45 44 43 42 41]"),
            "{}",
            r("grow-front")
        );
        // The item is worked out (n 46) before the local is found not to be a list.
        let e = error_of(&mut m, "lput-bad").to_lowercase();
        assert!(
            e.contains("expected input to be a list"),
            "{}: {e}",
            r("lput-bad")
        );
        assert!(yes(&mut m, "n = 46"), "{}", r("n after lput-bad"));
        // bumps 47..56: k = 3 0 1 2 3 0 1 2 3 0
        assert!(yes(&mut m, "counts = [3 2 2 3]"), "{}", r("counts"));
        assert!(
            yes(&mut m, "replace-alias = [[9 2 3] [1 2 3]]"),
            "{}",
            r("replace-alias")
        );
        let e = error_of(&mut m, "replace-past");
        assert!(
            e.contains("Can't find element 5"),
            "{}: {e}",
            r("replace-past")
        );
        assert!(yes(&mut m, "n = 57"), "{}", r("n after replace-past"));
        assert!(
            yes(&mut m, "replace-string = \"axc\""),
            "{}",
            r("replace-string")
        );
        // Not a list or string: NetLogo works the value out before it fails.
        let e = error_of(&mut m, "replace-not-list").to_lowercase();
        assert!(
            e.contains("expected input to be"),
            "{}: {e}",
            r("replace-not-list")
        );
        assert!(yes(&mut m, "n = 58"), "{}", r("n after replace-not-list"));
        // carefully sees the local as it was before the failed lput.
        assert!(yes(&mut m, "first caught = 5"), "{}", r("caught local"));
        assert!(
            yes(
                &mut m,
                "member? \"expected input to be a list\" last caught"
            ),
            "{}",
            r("caught message")
        );
        // The locals around the call are read and set in their slots, in machine code too.
        assert!(
            yes(&mut m, "kprog = n-values 50 [ i -> (i + 1) * 2 ]"),
            "{}",
            r("kprog")
        );
        assert!(
            yes(&mut m, "kprog-fput = n-values 50 [ i -> 50 - i ]"),
            "{}",
            r("kprog-fput")
        );
        assert!(
            yes(&mut m, "kprog-after = (list 50 n-values 50 [ i -> i ])"),
            "{}",
            r("kprog-after")
        );
        assert!(
            yes(&mut m, "kprog-replace = [50 [150 138 141 144 147]]"),
            "{}",
            r("kprog-replace")
        );
        assert!(
            yes(
                &mut m,
                "kprog-two = (list 45 55 n-values 45 [ i -> 100 ] n-values 45 [ i -> 2 * (45 - i) - 100 ])"
            ),
            "{}",
            r("kprog-two")
        );
        assert!(
            yes(
                &mut m,
                "kprog-half = (list 20 n-values 40 [ i -> (i + 1) * 1.5 ])"
            ),
            "{}",
            r("kprog-half")
        );
        m.run("set n 0").unwrap();
        assert!(
            yes(
                &mut m,
                "kprog-call = (list 40 n-values 40 [ i -> (i + 1) * 10 ]) and n = 40"
            ),
            "{}",
            r("kprog-call")
        );
    }
}

#[test]
fn lists_joined_in_place_leave_every_other_holder_alone() {
    let mut m = blank(CODE);
    let all = (1..=36)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let half = (1..=18)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let grown = format!("[{all}]");
    let grown_kept = format!("(list [{all}] [{half}])");
    for round in 0..ROUNDS {
        for (what, want) in [
            ("join-alias", "[[1 2 3 4 5] [1 2]]"),
            ("join-global", "[[1 2 1] [1 2]]"),
            ("join-other", "[[1 2 3 4 3 4] [3 4]]"),
            ("join-first", "[[3 4 5] [3 4]]"),
            ("join-self", "[1 2 1 2 1 2 1 2]"),
            ("join-item", "[[1 2 3] [[1 2]]]"),
            ("join-input", "[[1 2] [1 2 8 9]]"),
            ("join-reads", "[1 2 2 3 [1 2 2]]"),
            ("join-number", "[5 1]"),
            ("join-string", "(list \"xy\" \"\" nobody)"),
            ("join-fails", "[[1 2] \"failed\"]"),
            ("join-grow", grown.as_str()),
            ("join-grow-kept", grown_kept.as_str()),
            ("join-many", "[[] [1] [] [1 2 [3] \"x\" 1] [2 3]]"),
        ] {
            m.run("set n 0").unwrap();
            assert!(
                yes(&mut m, &format!("{what} = {want}")),
                "round {round}: {what} gave {:?}, not {want}",
                m.report(what)
            );
        }
    }
}

/// The same lists in code compiled at once: a body's locals are read and set in their slots
/// around the closure that changes the list, whatever the JIT keeps in registers. The test runs
/// the two above again as a child process, as the JIT's settings are fixed for a process.
#[cfg(feature = "jit")]
#[test]
fn lists_changed_in_place_in_machine_code() {
    let exe = std::env::current_exe().unwrap();
    for (name, env) in [
        (
            "at once",
            [
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "0"),
                ("LOGOS_JIT_SYNC", "1"),
            ],
        ),
        (
            "after warming up",
            [
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "2"),
                ("LOGOS_JIT_SYNC", "1"),
            ],
        ),
    ] {
        let mut command = std::process::Command::new(&exe);
        command.args([
            "--exact",
            "lists_changed_in_place_leave_every_other_holder_alone",
            "lists_joined_in_place_leave_every_other_holder_alone",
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
        let ran = command.envs(env).output().unwrap();
        assert!(
            ran.status.success(),
            "machine code ({name}): {} {}",
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
        // The child ran the tests: both ran and passed.
        let out = String::from_utf8_lossy(&ran.stdout);
        assert!(out.contains("2 passed"), "machine code ({name}): {out}");
    }
}
