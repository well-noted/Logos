//! When the agent running a procedure dies before it is done: NetLogo 7.0.4 ends a command
//! procedure quietly, and a reporter procedure with "the NAME procedure failed to report a
//! result". After an `ask`, the agent that asked stops if it is now dead; after `of`, it goes
//! on. Recorded from NetLogo 7.0.4 headless on 2026-11-23 as a black box (`run-case` below,
//! the same program), with `out` and the number of turtles after each
//! case. In case 1, `with` tests turtle 0 first, which runs `killer` and so kills itself; case
//! 8 checks the random numbers drawn before the error.

mod common;

use common::{language, with_big_stack};
use logos_engine_native::Value;
use logos_engine_native::model::{Interface, Model};
use logos_engine_native::topology::Topology;

const CODE: &str = r#"globals [ out ]
to note [ x ] set out lput x out end
to-report killer ask myself [ die ] report true end
to-report killer-noting ask myself [ die ] note "after-in-reporter" report true end
to-report self-killer die report true end
to killer-cmd ask myself [ die ] note "after-in-command" end
to-report of-killer ask myself [ die ] report 5 end
to-report fall-off if false [ report 1 ] end
to run-case [ n ]
  clear-all set out [] crt 3 [ setxy 0 0 ]
  if n = 1 [ carefully [ ask turtle 0 [ note count turtles with [ distance myself <= 1 and killer ] note "after-with" ] note "after-ask" ] [ note error-message ] ]
  if n = 2 [ carefully [ ask turtle 0 [ note count turtles with [ killer-noting ] note "after-with" ] note "after-ask" ] [ note error-message ] ]
  if n = 3 [ carefully [ ask turtle 0 [ ask turtle 1 [ killer-cmd note "after-cmd-in-1" ] note "after-inner-ask" ] note "after-ask" ] [ note error-message ] ]
  if n = 4 [ carefully [ ask turtle 0 [ note [ of-killer ] of turtle 1 note "after-of" ] note "after-ask" ] [ note error-message ] ]
  if n = 5 [ carefully [ ask turtle 0 [ note [ self-killer ] of turtle 1 note "after-of" ] note "after-ask" ] [ note error-message ] ]
  if n = 6 [ carefully [ ask turtle 0 [ note self-killer note "after-self" ] note "after-ask" ] [ note error-message ] ]
  if n = 7 [ ask turtle 0 [ note count turtles with [ killer ] ] note "after-ask-no-carefully" ]
  if n = 8 [ random-seed 3 carefully [ ask turtle 0 [ note count turtles with [ random 10 >= 0 and killer ] ] ] [ note error-message ] note random 1000 note count turtles ]
  if n = 9 [ carefully [ note fall-off ] [ note error-message ] ]
  if n = 11 [ carefully [ ask turtle 0 [ note fall-off ] ] [ note error-message ] ]
end"#;

#[test]
fn a_procedure_whose_agent_dies_ends_as_netlogos_does() {
    with_big_stack(|| {
        let topology = Topology::new((-25, 25), (-4, 4), true, false).unwrap();
        let interface = Interface {
            globals: Vec::new(),
            plots: Vec::new(),
        };
        let mut m = Model::new(language(), &[CODE], &interface, topology, 0).unwrap();
        // (case, NetLogo's `out` and turtle count after it)
        let cases: &[(u32, &str)] = &[
            (
                1,
                "[the KILLER procedure failed to report a result] turtles 2",
            ),
            (
                2,
                "[the KILLER-NOTING procedure failed to report a result] turtles 2",
            ),
            (3, "[after-in-command after-cmd-in-1 after-ask] turtles 2"),
            (4, "[5 after-of after-ask] turtles 2"),
            (
                5,
                "[the SELF-KILLER procedure failed to report a result] turtles 2",
            ),
            (
                6,
                "[the SELF-KILLER procedure failed to report a result] turtles 2",
            ),
            (
                8,
                "[the KILLER procedure failed to report a result 409 2] turtles 2",
            ),
            (
                9,
                "[Reached end of reporter procedure without REPORT being called.] turtles 3",
            ),
            (
                11,
                "[Reached end of reporter procedure without REPORT being called.] turtles 3",
            ),
        ];
        let mut differ = Vec::new();
        for (n, want) in cases {
            m.run(&format!("run-case {n}")).unwrap();
            let got = m.report("(word out \" turtles \" count turtles)").unwrap();
            let Value::String(got) = got else {
                panic!("a string")
            };
            if &*got != *want {
                differ.push(format!("case {n}: NetLogo {want}, native {got}"));
            }
        }
        // Uncaught, the error stops the run with NetLogo's text.
        let err = m.run("run-case 7").expect_err("an error");
        if !err
            .to_string()
            .contains("the KILLER procedure failed to report a result")
        {
            differ.push(format!("case 7: native {err}"));
        }
        assert!(differ.is_empty(), "{}", differ.join("\n"));
    });
}
