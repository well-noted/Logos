//! A procedure call's inputs give the same values and the same errors, worked out in the same
//! order, on every engine the suite runs (closures, the JIT at once and after warming up, no
//! JIT, the tree):
//!
//! - inputs read where they are (a local, a constant, a global, an agent's own variable, a
//!   link's ends, an item of a list) and inputs worked out by code, mixed in one call;
//! - the inputs are worked out left to right, and an input that fails stops the call after
//!   the inputs before it were worked out;
//! - a procedure that changes its input changes its own copy: the caller's local keeps its
//!   value, a list included;
//! - a caller's local given to a procedure that never changes that input is lent to it for the
//!   call (`Machine::call_slotted`): the local has its value again after the call, however the
//!   call ends (a report, a `stop`, an error caught by `carefully`), when it is given twice in
//!   one call, when the callee copies it and changes the copy, in a call within the callee and
//!   for the input of an anonymous procedure run in place.

mod common;

use std::sync::{Arc, OnceLock};

use logos_engine_native::{Interface, Model, Topology};
use logos_syntax::Language;

/// A model with this code in the blank model's world.
fn blank(code: &str) -> Model {
    static LANGUAGE: OnceLock<Arc<Language>> = OnceLock::new();
    let language =
        LANGUAGE.get_or_init(|| Arc::new(Language::from_table(&common::table()).unwrap()));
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

const CODE: &str = r#"globals [ n g got ]
turtles-own [ energy ]
patches-own [ soil ]
to-report bump set n n + 1 report n end
to-report three [ a b c ] report (list a b c) end
to-report two [ a b ] report (list a b) end
to-report grow [ l ] set l lput 9 l report l end
to-report renamed [ s ] set s word s "!" report s end
to keep [ a b ] set got (list a b) end
to-report copied [ l ] let m l set m lput 0 m report (list l m) end
to-report fails [ a ] report a * a end
to stopper [ a ] if a = "s" [ stop ] set got a end
to-report depth [ l k ] if k = 0 [ report l ] report depth (lput k l) (k - 1) end
to-report outer [ l ] report two l (depth l 1) end

to-report ci-places
  set g "glob"
  let x 4 let l [5 6 7]
  report (list (three x "c" g) (three (item 1 l) (x + 1) (two x l)) (two [ who ] of turtle 1 2))
end
to-report ci-order
  set n 0
  let a three bump bump bump
  keep bump (bump * 10)
  report (list a got n)
end
to-report ci-agents
  clear-all
  create-turtles 2 [ set energy who * 3 + 1 ]
  ask patches [ set soil pxcor ]
  ask turtle 0 [ create-link-with turtle 1 ]
  ask turtle 1 [ setxy 3 0 ]
  report (list ([ two energy who ] of turtle 1) ([ two end1 end2 ] of link 0 1) ([ two soil energy ] of turtle 1)
    ([ three pxcor pcolor soil ] of patch 2 0))
end
to-report ci-copies
  let a [1 2] let s "s"
  let b grow a
  let c renamed s
  report (list a b s c (grow a) a)
end
to-report ci-lent
  set got 0
  let a [1 2] let s "s" let r []
  let p two a a
  let q copied a
  carefully [ let x fails s ] [ set r lput error-message r ]
  stopper s
  let d depth a 2
  let o outer a
  let f []
  foreach [3 4] [ x -> set f lput (two x x) f ]
  report (list p q a s length r got d o f)
end
to-report ci-errors
  set n 0
  let out []
  let l [1] let z 0
  carefully [ let x three bump (item 5 l) bump ] [ set out lput (list n error-message) out ]
  carefully [ keep bump (1 / z) ] [ set out lput (list n error-message) out ]
  carefully [ let x two bump [ energy ] of nobody ] [ set out lput (list n error-message) out ]
  report out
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
fn call_inputs_keep_their_values_order_and_errors() {
    let mut m = blank(CODE);
    m.run("ca crt 2").unwrap();
    let first = format!("{:?}", m.report("ci-errors").unwrap());
    for round in 0..ROUNDS {
        let check = |m: &mut Model, test: &str| {
            if !yes(m, test) {
                let got = test.split(" = ").next().map(|lhs| m.report(lhs));
                panic!("round {round}: {test}: got {got:?}");
            }
        };
        check(
            &mut m,
            "ci-places = (list [4 \"c\" \"glob\"] (list 6 5 (list 4 [5 6 7])) [1 2])",
        );
        check(&mut m, "ci-order = [[1 2 3] [4 50] 5]");
        check(
            &mut m,
            "ci-agents = (list [4 1] (list turtle 0 turtle 1) [3 4] [2 0 2])",
        );
        check(
            &mut m,
            "ci-copies = [[1 2] [1 2 9] \"s\" \"s!\" [1 2 9] [1 2]]",
        );
        check(
            &mut m,
            "ci-lent = [[[1 2] [1 2]] [[1 2] [1 2 0]] [1 2] \"s\" 1 0 [1 2 2 1] [[1 2] [1 2 1]] [[3 3] [4 4]]]",
        );
        // The errors, with how many inputs were worked out before them, the same every round.
        check(&mut m, "map first ci-errors = [1 2 3]");
        assert_eq!(
            format!("{:?}", m.report("ci-errors").unwrap()),
            first,
            "round {round}: the errors changed"
        );
    }
    // For `every_engine_agrees`, which compares the texts across engines.
    println!("ERRORS {first:?}");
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
    let test = "call_inputs_keep_their_values_order_and_errors";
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
