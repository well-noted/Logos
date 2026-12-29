//! NetLogo 7.0.4's own bug, which Logos gives too: an anonymous reporter's input with the name
//! of a `let` written before it in the procedure, in a block that has ended, reads that `let`
//! instead of the value it was given, and Java's null where the `let` never ran
//! (`src/compile/shared_lets.rs` has the rule). Each case below ran in NetLogo 7.0.4 headless on
//! 2026-12-26 (a `HeadlessWorkspace` reporting `p`, each case its own model); the value is as
//! NetLogo writes it readably, or the error's message. Each case runs 40 times in one model, past
//! the 32 runs after which machine code is made for a body, so with `LOGOS_JIT` on the last runs
//! are machine code; the modes must all give these.
//!
//! Left different (the null reaching places Logos doesn't give NetLogo's Java failures for): a
//! reporter procedure reporting the null itself, which NetLogo takes for no report at all
//! ("Reached end of reporter procedure without REPORT being called."), `sentence` given it
//! (`scala.MatchError`) and `remove-duplicates` of a list holding it (a NullPointerException);
//! Logos reports the null there.

mod common;

use logos_engine_native::{Model, Parallel, ParallelMode};

/// The error of the null where a number is taken.
const NPE_NUMBER: &str = "java.lang.NullPointerException: Cannot invoke \"java.lang.Double.doubleValue()\" because \"<local2>\" is null";
/// The error of the null where a TRUE/FALSE is taken.
const NPE_BOOLEAN: &str = "java.lang.NullPointerException: Cannot invoke \"java.lang.Boolean.booleanValue()\" because \"<local2>\" is null";

/// (what the case shows, its code defining `p`, NetLogo's value of `p` or its error).
const CASES: &[(&str, &str, &str)] = &[
    // The cases measured first: the `let`'s block ran, did not run, a `foreach`'s anonymous
    // command, and a `let` written after the reporter.
    (
        "block ran",
        "to-report p if true [ let n 100 ] report map [ [n] -> n * 2 ] [1 2 3] end",
        "[200 200 200]",
    ),
    (
        "block did not run",
        "to-report p if false [ let n 100 ] report map [ [n] -> n * 2 ] [1 2 3] end",
        NPE_NUMBER,
    ),
    (
        "anonymous command",
        "to-report p let o [] if true [ let n 100 ] foreach [1 2 3] [ [n] -> set o lput (n * 2) o ] report o end",
        "[2 4 6]",
    ),
    (
        "let written after",
        "to-report p let r map [ [n] -> n * 2 ] [1 2 3] if true [ let n 100 ] report r end",
        "[2 4 6]",
    ),
    (
        "unbracketed input",
        "to-report p if true [ let n 100 ] report map [ n -> n * 2 ] [1 2 3] end",
        "[200 200 200]",
    ),
    (
        "names in other cases",
        "to-report p if true [ let N 100 ] report map [ [n] -> n ] [7 8] end",
        "[100 100]",
    ),
    (
        "command procedure",
        "to c if true [ let n 100 ] set out map [ [n] -> n * 2 ] [1 2 3] end to-report p c report out end",
        "[200 200 200]",
    ),
    // The null as values and in messages.
    (
        "null as a value",
        "to-report p if false [ let n 100 ] report map [ [n] -> n ] [1 2 3] end",
        "[<null> <null> <null>]",
    ),
    (
        "null in word",
        "to-report p if false [ let n 1 ] report map [ [n] -> (word \"a\" n) ] [1] end",
        "[\"a<null>\"]",
    ),
    (
        "null in list",
        "to-report p if false [ let n 1 ] report map [ [n] -> list n 1 ] [1] end",
        "[[<null> 1]]",
    ),
    (
        "null equal to itself only",
        "to-report p if false [ let n 1 ] report map [ [n] -> (list (n = n) (n = 0) (n != 1) (n = nobody)) ] [1] end",
        "[[true false true false]]",
    ),
    (
        "null kinds",
        "to-report p if false [ let n 1 ] report map [ [n] -> (list is-number? n is-string? n member? n [1]) ] [1] end",
        "[[false false false]]",
    ),
    (
        "null first in arithmetic",
        "to-report p if false [ let n 1 ] report map [ [n] -> 1 + 2 * n ] [1] end",
        NPE_NUMBER,
    ),
    (
        "null deep in arithmetic",
        "to-report p if false [ let n 1 ] report map [ [x] -> map [ [n] -> list (x * 2) ((x + 1) * (n + 1)) ] [1] ] [1] end",
        NPE_NUMBER,
    ),
    (
        "null to a math reporter",
        "to-report p if false [ let n 1 ] report map [ [n] -> sqrt n ] [1] end",
        NPE_NUMBER,
    ),
    (
        "null as an index",
        "to-report p if false [ let n 1 ] report map [ [n] -> item n [1 2] ] [1] end",
        NPE_NUMBER,
    ),
    (
        "null to not",
        "to-report p if false [ let n 1 ] report map [ [n] -> not n ] [1] end",
        NPE_BOOLEAN,
    ),
    (
        "null to and",
        "to-report p if false [ let n 1 ] report map [ [n] -> n and true ] [1] end",
        NPE_BOOLEAN,
    ),
    (
        "null to precision",
        "to-report p if false [ let n 1 ] report map [ [n] -> precision n 2 ] [1] end",
        "PRECISION expected input to be a number.",
    ),
    (
        "null to ifelse-value",
        "to-report p if false [ let n 1 ] report map [ [n] -> ifelse-value n [ 1 ] [ 2 ] ] [1] end",
        "IFELSE-VALUE expected input to be a TRUE/FALSE.",
    ),
    (
        "null to first",
        "to-report p if false [ let n 1 ] report map [ [n] -> first n ] [1] end",
        "FIRST expected input to be a string or list.",
    ),
    (
        "null to fput",
        "to-report p if false [ let n 1 ] report map [ [n] -> fput 1 n ] [1] end",
        "java.lang.NullPointerException: Cannot invoke \"org.nlogo.core.LogoList.fput(Object)\" because \"<local3>\" is null",
    ),
    (
        "null to count",
        "to-report p if false [ let n 1 ] report map [ [n] -> count n ] [1] end",
        "java.lang.NullPointerException: Cannot invoke \"org.nlogo.agent.AgentSet.count()\" because \"<local2>\" is null",
    ),
    (
        "null compared",
        "to-report p if false [ let n 1 ] report filter [ [n] -> 1 < n ] [1] end",
        "The < operator can only be used on two numbers, two strings, or two agents of the same type, but not on a number and a null.",
    ),
    (
        "carefully doesn't catch the null's failure",
        "to-report p if false [ let n 5 ] let r 0 carefully [ set r map [ [n] -> n * 2 ] [0] ] [ set r error-message ] report r end",
        NPE_NUMBER,
    ),
    // Which `let` is read: the shared slot holds what the last `let` of the name to run gave it.
    (
        "two lets ran",
        "to-report p if true [ let n 1 ] if true [ let n 2 ] report map [ [n] -> n ] [7 8] end",
        "[2 2]",
    ),
    (
        "second let did not run",
        "to-report p if true [ let n 1 ] if true [ let n 2 ] if false [ let n 3 ] report map [ [n] -> n ] [7] end",
        "[2]",
    ),
    (
        "let of another name",
        "to-report p if true [ let m 3 ] if false [ let n 5 ] report map [ [n] -> n ] [0] end",
        "[<null>]",
    ),
    (
        "set after the let",
        "to-report p if true [ let n 5 set n n + 1 ] report map [ [n] -> n ] [0] end",
        "[6]",
    ),
    (
        "read as the reporter runs",
        "to-report p if true [ let n 1 ] let f [ [n] -> n ] if true [ let n 2 ] report (runresult f 0) end",
        "2",
    ),
    (
        "loop",
        "to-report p let k 0 repeat 3 [ set k k + 1 let n k ] report map [ [n] -> n ] [0] end",
        "[3]",
    ),
    (
        "nested blocks",
        "to-report p if true [ let n 5 if true [ let m 6 ] ] report map [ [m] -> m ] [7 8] end",
        "[6 6]",
    ),
    (
        "reporter in a block",
        "to-report p if true [ let n 5 ] if true [ report map [ [n] -> n ] [7 8] ] report 0 end",
        "[5 5]",
    ),
    (
        "ifelse",
        "to-report p ifelse false [ let n 100 ] [ let n 200 ] report map [ [n] -> n ] [7 8] end",
        "[200 200]",
    ),
    (
        "while, carefully, with-local-randomness, every",
        "to-report p let k 0 while [ k < 1 ] [ let a 1 set k k + 1 ] carefully [ let b 2 ] [ ] with-local-randomness [ let c 3 ] every 0 [ let d 4 ] report (map [ [a b c d] -> (list a b c d) ] [7] [7] [7] [7]) end",
        "[[1 2 3 4]]",
    ),
    (
        "create-turtles",
        "to-report p crt 1 [ let n 5 ] report map [ [n] -> n ] [0] end",
        "[5]",
    ),
    (
        "create-turtles, none made",
        "to-report p crt 0 [ let n 5 ] report map [ [n] -> n ] [0] end",
        "[<null>]",
    ),
    // `ask` keeps its `let`s out of the slot, unless the name has one from a `let` outside it.
    (
        "ask",
        "to-report p crt 1 ask turtles [ let n 5 ] report map [ [n] -> n ] [7 8] end",
        "[7 8]",
    ),
    (
        "ask after a let",
        "to-report p if true [ let n 6 ] crt 1 ask turtles [ let n 5 ] report map [ [n] -> n ] [0] end",
        "[5]",
    ),
    (
        "ask before a let written later",
        "to-report p crt 1 ask turtles [ let n 5 ] let r map [ [n] -> n ] [0] if false [ let n 6 ] report r end",
        "[5]",
    ),
    (
        "reporter in an ask",
        "turtles-own [ v ] to-report p if true [ let n 5 ] crt 1 ask turtles [ set v map [ [n] -> n ] [7] ] report [v] of turtle 0 end",
        "[5]",
    ),
    // A `let` an anonymous procedure keeps is not in the slot, nor is any of its name.
    (
        "kept by an anonymous reporter",
        "to-report p if true [ let n 5 let f [ -> n ] ] report map [ [n] -> n ] [0] end",
        "[0]",
    ),
    (
        "kept by an anonymous reporter written later",
        "to-report p if true [ let n 5 ] let r map [ [n] -> n ] [0] if true [ let n 6 let f [ -> n ] ] report r end",
        "[0]",
    ),
    (
        "kept by a foreach",
        "to-report p if true [ let n 5 foreach [1] [ x -> set g n ] ] report map [ [n] -> n ] [0] end",
        "[0]",
    ),
    (
        "anonymous command keeping something else",
        "to-report p if true [ let n 5 let f [ -> set g 1 ] ] report map [ [n] -> n ] [0] end",
        "[5]",
    ),
    (
        "kept in another procedure",
        "to-report p if true [ let n 5 ] report map [ [n] -> n ] [0] end to-report q let n 1 let f [ -> n ] report f end",
        "[5]",
    ),
    (
        "let of two names",
        "to-report p if true [ let [ n m ] [ 1 2 ] ] report map [ [n] -> n ] [0] end",
        "[0]",
    ),
    // Inside anonymous commands nothing is shared.
    (
        "let in a foreach",
        "to-report p foreach [1] [ let n 100 ] report map [ [n] -> n ] [7 8] end",
        "[7 8]",
    ),
    (
        "reporter in an anonymous command",
        "to-report p let o [] if true [ let n 100 ] foreach [1 2] [ [x] -> set o lput (map [ [n] -> n ] [5]) o ] report o end",
        "[[5] [5]]",
    ),
    (
        "reporter in a run anonymous command",
        "to-report p let o [] if true [ let n 5 ] run [ -> set o map [ [n] -> n ] [7] ] report o end",
        "[7]",
    ),
    // The primitives that run anonymous reporters, several inputs, nesting.
    (
        "filter",
        "to-report p if true [ let n 5 ] report filter [ [n] -> n > 4 ] [1 7] end",
        "[1 7]",
    ),
    (
        "reduce, second input",
        "to-report p if true [ let b 100 ] report reduce [ [a b] -> a + b ] [1 2 3] end",
        "201",
    ),
    (
        "reduce, first input",
        "to-report p if true [ let a 100 ] report reduce [ [a b] -> a + b ] [1 2 3] end",
        "103",
    ),
    (
        "sort-by",
        "to-report p if true [ let a 100 ] report sort-by [ [a b] -> a < b ] [3 1 2] end",
        "[3 1 2]",
    ),
    (
        "sort-by, null",
        "to-report p if false [ let a 1 ] report sort-by [ [a b] -> a < b ] [1 2] end",
        "The < operator can only be used on two numbers, two strings, or two agents of the same type, but not on a null and a number.",
    ),
    (
        "n-values",
        "to-report p if true [ let i 5 ] report n-values 2 [ i -> i ] end",
        "[5 5]",
    ),
    (
        "map of two lists",
        "to-report p if true [ let y 100 ] report (map [ [x y] -> x + y ] [1 2] [10 20]) end",
        "[101 102]",
    ),
    (
        "runresult",
        "to-report p if true [ let n 100 ] let f [ [n] -> n ] report (runresult f 5) end",
        "100",
    ),
    (
        "anonymous command's inputs",
        "to-report p let o [] if true [ let n 5 ] (foreach [1] [2] [ [m n] -> set o lput (m + n) o ]) report o end",
        "[3]",
    ),
    (
        "nested reporter",
        "to-report p if true [ let n 100 ] report map [ [x] -> map [ [n] -> n ] [1 2] ] [7 8] end",
        "[[100 100] [100 100]]",
    ),
    (
        "outer input read by a nested reporter",
        "to-report p if true [ let n 100 ] report map [ [n] -> map [ [m] -> m + n ] [1 2] ] [7 8] end",
        "[[101 102] [101 102]]",
    ),
    (
        "reporter made in one procedure, run in another",
        "to-report p report (runresult mk 7) end to-report mk if true [ let n 5 ] report [ [n] -> n ] end",
        "5",
    ),
    (
        "procedure's input",
        "to-report p report f 9 end to-report f [ k ] if true [ let n k ] report map [ [n] -> n ] [0] end",
        "[9]",
    ),
    // Text run reads the slot too.
    (
        "runresult text, two lets",
        "to-report p if true [ let n 1 ] if false [ let n 2 ] report runresult \"n\" end",
        "1",
    ),
    (
        "runresult text, let not run",
        "to-report p if false [ let n 1 ] report runresult \"n\" end",
        "failed to report a result",
    ),
    (
        "runresult text, let not run, arithmetic",
        "to-report p if false [ let n 1 ] report runresult \"n * 2\" end",
        NPE_NUMBER,
    ),
    (
        "runresult text with an input of the let's name",
        "to-report p if true [ let n 100 ] report runresult \"map [ [n] -> n ] [7 8]\" end",
        "There is already a local variable here called N",
    ),
    (
        "run text inside the reporter",
        "to-report p if true [ let n 5 ] report map [ [n] -> runresult \"n\" ] [7] end",
        "[5]",
    ),
];

#[test]
fn reporter_inputs_read_ended_lets_as_netlogo_does() {
    let mut wrong = Vec::new();
    for (what, code, want) in CASES {
        let code = format!("globals [ out g ]\n{code}");
        let mut m = common::blank(&code);
        for round in 0..40 {
            m.run("clear-all").unwrap();
            let got = match m.report("p") {
                Ok(v) => logos_engine_native::dump::dump(m.world(), &v, true),
                Err(e) => e.to_string(),
            };
            if got != *want {
                wrong.push(format!("{what} (run {round}): got {got}, NetLogo {want}"));
                break;
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// With the bug off ([`Model::set_netlogo_let_quirk`]): the value of `p` in the same code.
const OFF: &[(&str, &str)] = &[
    ("block ran", "[2 4 6]"),
    ("block did not run", "[2 4 6]"),
    ("unbracketed input", "[2 4 6]"),
    ("names in other cases", "[7 8]"),
    ("command procedure", "[2 4 6]"),
    ("null as a value", "[1 2 3]"),
    ("two lets ran", "[7 8]"),
    ("set after the let", "[0]"),
    ("read as the reporter runs", "0"),
    ("loop", "[0]"),
    ("ask after a let", "[0]"),
    ("reporter in an ask", "[7]"),
    ("reduce, second input", "6"),
    ("sort-by", "[1 2 3]"),
    ("n-values", "[0 1]"),
    ("outer input read by a nested reporter", "[[8 9] [9 10]]"),
    // Text given to `run` reads the procedure's `let`s either way.
    ("runresult text, two lets", "1"),
];

/// The code of the case named `what`, with the globals the cases use.
fn case(what: &str) -> (String, &'static str) {
    let (_, code, want) = CASES
        .iter()
        .find(|(w, _, _)| *w == what)
        .unwrap_or_else(|| panic!("no case {what}"));
    (format!("globals [ out g ]\n{code}"), want)
}

/// `p` of `m` after `clear-all`, as NetLogo writes it readably, or the error's message.
fn p(m: &mut Model) -> String {
    m.run("clear-all").unwrap();
    match m.report("p") {
        Ok(v) => logos_engine_native::dump::dump(m.world(), &v, true),
        Err(e) => e.to_string(),
    }
}

#[test]
fn with_netlogos_bug_off_an_input_reads_its_value_in_every_mode() {
    let mut wrong = Vec::new();
    for (what, off) in OFF {
        let (code, on) = case(what);
        for jit in [false, true] {
            let mut m = common::blank(&code);
            // A build without machine code runs the closures or the tree.
            let jit = jit && m.set_jit(true).is_ok() && Model::jit_available().is_ok();
            m.set_netlogo_let_quirk(false).unwrap();
            assert!(!m.netlogo_let_quirk());
            for round in 0..40 {
                let got = p(&mut m);
                if got != *off {
                    wrong.push(format!(
                        "{what} (jit {jit}, run {round}): got {got}, want {off}"
                    ));
                    break;
                }
            }
            // And back on, NetLogo's value.
            m.set_netlogo_let_quirk(true).unwrap();
            let got = p(&mut m);
            if got != on {
                wrong.push(format!(
                    "{what} (jit {jit}, on again): got {got}, NetLogo {on}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn text_compiled_later_follows_the_setting() {
    let asked = "to go if true [ let n 5 ] show map [ [n] -> n ] [7] end";
    for (on, want) in [(true, "[5]"), (false, "[7]"), (true, "[5]")] {
        let mut m = common::blank(asked);
        m.set_netlogo_let_quirk(on).unwrap();
        m.run("go").unwrap();
        assert!(m.output().contains(want), "on {on}: {}", m.output());
    }
}

#[test]
fn parallel_mode_follows_the_setting() {
    let code = "turtles-own [ v ]
        to-report p
          if true [ let n 5 ]
          crt 4000
          ask turtles [ set v first map [ [n] -> n ] [7] ]
          report remove-duplicates [v] of turtles
        end";
    for (on, want) in [(true, "[5]"), (false, "[7]")] {
        for mode in [ParallelMode::Exact, ParallelMode::Fast] {
            let mut m = common::blank(code);
            m.set_netlogo_let_quirk(on).unwrap();
            m.set_parallel(Some(Parallel {
                mode,
                ..Parallel::threads(4)
            }))
            .unwrap();
            assert_eq!(p(&mut m), want, "on {on}, {mode:?}");
        }
    }
}
