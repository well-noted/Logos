//! `stop` in a procedure that a job's own commands call: a button's commands, those typed, or an
//! experiment's. The commands after the call still run. The job has stopped when they end, which
//! is what ends a forever button or an experiment's run, unless a procedure called later, or text
//! run later, ended without `stop`. A `stop` in text that an anonymous command runs stops the job
//! whatever comes later. A call from what an `ask`, `carefully`,
//! `with-local-randomness` or `without-interruption` runs has no part in this.
//! Every answer is NetLogo 7.0.4's, recorded by running the same commands through its bridge, so
//! no NetLogo is needed here. Each case is the commands of a job that ran after `setup`, again and
//! again until it stopped, at most four times; then how it ended, how often it ran before that,
//! `ticks` and `told`.

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ told ]
to setup clear-all create-turtles 2 reset-ticks end
to go if ticks = 2 [ stop ] tick end
to inner stop end
to outer inner tick end
to loops loop [ stop ] end
to inner-with [ x ] set told told + x stop end
to runs [ f ] (run f) set told told + 1 end
to runs-last [ f ] (run f) end
to runs-asking [ f ] ask turtle 0 [ run f ] set told told + 1 end
to stops-by-text run "stop" set told told + 1 end
to stops-in-foreach foreach [ 1 2 ] [ x -> set told told + x stop ] end
to-report stopper report [ -> inner ] end
to-report stopping report [ -> stop ] end
to-report ticker report [ -> inner tick ] end
to-report counted inner report 1 end
to fine set told told + 1 end
to fine-with [ x ] set told told + x end
to nothing end
to failing error "no" end
to asking ask turtles [ fine ] end
to-report one report 1 end
to-report one-of-two [ x ] report x end
to refused ask turtles [ foreach [ 1 ] [ x -> stop ] ] set told told + 1 end
to refused-below refused set told told + 10 end
to anon-in-text run "foreach [ 1 ] [ x -> stop ]" set told told + 1 end
to anon-in-text-below anon-in-text set told told + 10 end
to anon-run-in-text run "run [ -> stop ] set told told + 100" set told told + 1 end
to refused-fine refused fine set told told + 10 end
to refused-if refused if true [ set told told + 10 ] set told told + 100 end
to lambda-text run [ -> run "stop" ] set told told + 1 end
to lambda-text-below lambda-text set told told + 10 end
to foreach-text foreach [ 1 2 ] [ x -> run "stop" set told told + 100 ] set told told + 1 end
to careful-text carefully [ run [ -> run "stop" ] ] [ ] set told told + 1 end
to asking-text ask turtles [ run [ -> run "stop" ] ] set told told + 1 end
to-report rep-text run [ -> run "stop" ] report 1 end"#;

/// (the commands, how they ended: `ran`, `stopped` or an error, how often they ran before, `ticks`, `told`).
const CASES: &[(&str, &str, u32, f64, f64)] = &[
    ("inner tick", "stopped", 0, 1.0, 0.0),
    ("runs [ -> inner ] tick", "ran", 4, 4.0, 4.0),
    ("runs [ -> inner tick ] tick", "ran", 4, 8.0, 4.0),
    ("runs-last [ -> inner ] tick", "ran", 4, 4.0, 0.0),
    ("runs-asking [ -> inner ] tick", "ran", 4, 4.0, 4.0),
    ("run stopper tick", "stopped", 0, 1.0, 0.0),
    ("run ticker tick", "stopped", 0, 2.0, 0.0),
    ("run stopping tick", "stopped", 0, 0.0, 0.0),
    ("runs stopper tick", "ran", 4, 4.0, 4.0),
    ("runs stopping tick", "stopped", 0, 1.0, 0.0),
    ("runs [ -> stop ] tick", "stopped", 0, 1.0, 0.0),
    (
        "runs-asking [ -> stop ] tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    ("stops-by-text tick", "stopped", 0, 0.0, 0.0),
    ("stops-in-foreach tick", "stopped", 0, 1.0, 1.0),
    ("loops tick", "stopped", 0, 1.0, 0.0),
    ("inner-with 2 tick", "stopped", 0, 1.0, 2.0),
    ("if true [ inner-with 2 tick ] tick", "stopped", 0, 2.0, 2.0),
    ("ifelse true [ inner ] [ ] tick", "stopped", 0, 1.0, 0.0),
    (
        "(ifelse false [ ] true [ inner ] [ ]) tick",
        "stopped",
        0,
        1.0,
        0.0,
    ),
    ("ifelse false [ ] [ inner ] tick", "stopped", 0, 1.0, 0.0),
    ("while [ ticks < 3 ] [ inner tick ]", "stopped", 0, 3.0, 0.0),
    ("if true [ if true [ inner ] ] tick", "stopped", 0, 1.0, 0.0),
    (
        "if true [ repeat 2 [ inner ] tick ] tick",
        "stopped",
        0,
        2.0,
        0.0,
    ),
    ("if true [ outer ] tick", "ran", 4, 8.0, 0.0),
    ("if true [ go ] tick", "stopped", 1, 3.0, 0.0),
    ("every 0 [ inner ] tick", "stopped", 0, 1.0, 0.0),
    (
        "with-local-randomness [ inner tick ] tick",
        "ran",
        4,
        8.0,
        0.0,
    ),
    ("with-local-randomness [ stop ] tick", "ran", 4, 4.0, 0.0),
    ("ask patch 0 0 [ inner ] tick", "ran", 4, 4.0, 0.0),
    ("ask turtles [ run [ -> inner ] ] tick", "ran", 4, 4.0, 0.0),
    ("ask turtles [ if true [ inner ] ] tick", "ran", 4, 4.0, 0.0),
    ("create-turtles 1 [ inner ] tick", "ran", 4, 4.0, 0.0),
    (
        "let f [ -> inner ] ask turtles [ run f ] tick",
        "ran",
        4,
        4.0,
        0.0,
    ),
    (
        "let f [ -> inner ] ask turtle 0 [ run f ] tick",
        "ran",
        4,
        4.0,
        0.0,
    ),
    (
        "let f [ -> inner tick ] carefully [ run f ] [ ] tick",
        "ran",
        4,
        8.0,
        0.0,
    ),
    (
        "let f [ -> inner tick ] without-interruption [ run f ] tick",
        "ran",
        4,
        8.0,
        0.0,
    ),
    (
        "let f [ -> inner tick ] with-local-randomness [ run f ] tick",
        "ran",
        4,
        8.0,
        0.0,
    ),
    ("let f [ -> inner ] run f tick", "stopped", 0, 1.0, 0.0),
    ("let f [ -> stop ] run f tick", "stopped", 0, 0.0, 0.0),
    ("carefully [ inner ] [ ] inner tick", "stopped", 0, 1.0, 0.0),
    (
        r#"carefully [ error "no" ] [ inner tick ] tick"#,
        "stopped",
        0,
        2.0,
        0.0,
    ),
    (
        r#"carefully [ error "no" ] [ inner error "yes" ] tick"#,
        "yes",
        0,
        0.0,
        0.0,
    ),
    (
        "carefully [ if true [ inner tick ] ] [ ] tick",
        "ran",
        4,
        8.0,
        0.0,
    ),
    (
        "carefully [ foreach [ 1 2 ] [ x -> inner tick ] ] [ ] tick",
        "ran",
        4,
        12.0,
        0.0,
    ),
    (
        "carefully [ run [ -> inner tick ] ] [ ] tick",
        "ran",
        4,
        8.0,
        0.0,
    ),
    (
        "run [ -> run [ -> inner ] tick ] tick",
        "stopped",
        0,
        2.0,
        0.0,
    ),
    (
        "run [ -> if true [ inner ] tick ] tick",
        "stopped",
        0,
        2.0,
        0.0,
    ),
    (
        "run [ -> carefully [ inner ] [ ] tick ] tick",
        "ran",
        4,
        8.0,
        0.0,
    ),
    (r#"run "run [ -> inner ] tick" tick"#, "ran", 4, 8.0, 0.0),
    (
        r#"run "if true [ inner tick ] tick" tick"#,
        "ran",
        4,
        12.0,
        0.0,
    ),
    (r#"inner run "tick" tick"#, "ran", 4, 8.0, 0.0),
    (r#"inner error "no""#, "no", 0, 0.0, 0.0),
    (
        "inner ask turtles [ set told told + 1 ] tick",
        "stopped",
        0,
        1.0,
        2.0,
    ),
    ("tick set told counted", "ran", 4, 4.0, 1.0),
    ("set told counted tick", "ran", 4, 4.0, 1.0),
    (
        "(foreach [ 1 2 ] [ 3 4 ] [ [ x y ] -> inner set told told + x * y ]) tick",
        "stopped",
        0,
        1.0,
        11.0,
    ),
    (
        "foreach [ 1 2 ] [ x -> inner-with x ] tick",
        "stopped",
        0,
        1.0,
        3.0,
    ),
    (
        "foreach [ 1 2 ] [ x -> if x = 1 [ inner tick ] ] tick",
        "stopped",
        0,
        2.0,
        0.0,
    ),
    ("foreach [ ] [ x -> inner ] tick", "ran", 4, 4.0, 0.0),
    ("foreach [ 1 2 3 ] [ inner ] tick", "stopped", 0, 1.0, 0.0),
    ("repeat 0 [ inner ] tick", "ran", 4, 4.0, 0.0),
    (
        "loop [ inner tick if ticks > 2 [ stop ] ]",
        "stopped",
        0,
        3.0,
        0.0,
    ),
    ("if ticks = 1 [ inner ] tick", "stopped", 1, 2.0, 0.0),
    ("if ticks = 1 [ inner stop ] tick", "stopped", 1, 1.0, 0.0),
    (
        "let x 0 repeat 3 [ set x x + 1 inner set told told + x ] tick",
        "stopped",
        0,
        1.0,
        6.0,
    ),
    (
        "set told length map [ x -> x ] [ 1 2 ] inner tick",
        "stopped",
        0,
        1.0,
        2.0,
    ),
    ("no-display inner display tick", "stopped", 0, 1.0, 0.0),
    ("reset-timer inner tick", "stopped", 0, 1.0, 0.0),
    ("inner fine tick", "ran", 4, 4.0, 4.0),
    ("inner nothing tick", "ran", 4, 4.0, 0.0),
    ("inner outer tick", "ran", 4, 8.0, 0.0),
    ("inner fine-with 2 tick", "ran", 4, 4.0, 8.0),
    ("inner if true [ fine ] tick", "ran", 4, 4.0, 4.0),
    ("inner tick fine inner", "stopped", 0, 1.0, 1.0),
    ("fine inner tick", "stopped", 0, 1.0, 1.0),
    ("inner set told one tick", "ran", 4, 4.0, 1.0),
    ("inner set told counted tick", "ran", 4, 4.0, 1.0),
    ("inner set told one-of-two 3 tick", "ran", 4, 4.0, 3.0),
    ("inner fine-with one tick", "ran", 4, 4.0, 4.0),
    ("fine-with counted inner tick", "stopped", 0, 1.0, 1.0),
    ("inner-with counted tick", "stopped", 0, 1.0, 1.0),
    ("inner-with one tick", "stopped", 0, 1.0, 1.0),
    (r#"inner set told runresult "one" tick"#, "ran", 4, 4.0, 1.0),
    (r#"inner set told runresult "1" tick"#, "ran", 4, 4.0, 1.0),
    (
        "inner set told runresult [ -> 1 ] tick",
        "stopped",
        0,
        1.0,
        1.0,
    ),
    (
        "inner set told runresult [ -> one ] tick",
        "ran",
        4,
        4.0,
        1.0,
    ),
    (
        "inner set told first map [ x -> one ] [ 1 ] tick",
        "ran",
        4,
        4.0,
        1.0,
    ),
    ("inner if one = 1 [ tick ]", "ran", 4, 4.0, 0.0),
    ("inner run [ -> tick ] tick", "stopped", 0, 2.0, 0.0),
    ("inner run [ -> fine ] tick", "ran", 4, 4.0, 4.0),
    ("inner run [ -> set told one ] tick", "ran", 4, 4.0, 1.0),
    (
        "inner foreach [ 1 ] [ x -> tick ] tick",
        "stopped",
        0,
        2.0,
        0.0,
    ),
    ("inner foreach [ 1 ] [ x -> fine ] tick", "ran", 4, 4.0, 4.0),
    ("inner runs-last [ -> tick ] tick", "ran", 4, 8.0, 0.0),
    (r#"inner run "" tick"#, "ran", 4, 4.0, 0.0),
    (r#"inner run "inner" tick"#, "ran", 4, 4.0, 0.0),
    (
        r#"inner carefully [ run "tick" ] [ ] tick"#,
        "stopped",
        0,
        2.0,
        0.0,
    ),
    ("inner carefully [ tick ] [ ] tick", "stopped", 0, 2.0, 0.0),
    ("inner carefully [ fine ] [ ] tick", "stopped", 0, 1.0, 1.0),
    (
        "inner carefully [ set told one ] [ ] tick",
        "stopped",
        0,
        1.0,
        1.0,
    ),
    (
        "inner carefully [ failing ] [ ] tick",
        "stopped",
        0,
        1.0,
        0.0,
    ),
    (
        r#"inner carefully [ error "no" ] [ ] tick"#,
        "stopped",
        0,
        1.0,
        0.0,
    ),
    (
        r#"inner carefully [ error "no" ] [ fine ] tick"#,
        "ran",
        4,
        4.0,
        4.0,
    ),
    (
        "inner without-interruption [ fine ] tick",
        "stopped",
        0,
        1.0,
        1.0,
    ),
    (
        "inner with-local-randomness [ fine ] tick",
        "stopped",
        0,
        1.0,
        1.0,
    ),
    (
        "inner with-local-randomness [ tick ] tick",
        "stopped",
        0,
        2.0,
        0.0,
    ),
    ("inner ask turtles [ fine ] tick", "stopped", 0, 1.0, 2.0),
    (
        "inner ask turtles [ set told one ] tick",
        "stopped",
        0,
        1.0,
        1.0,
    ),
    (
        r#"inner ask turtles [ run "set told 1" ] tick"#,
        "stopped",
        0,
        1.0,
        1.0,
    ),
    ("inner asking tick", "ran", 4, 4.0, 8.0),
    (
        "inner create-turtles 1 [ fine ] tick",
        "stopped",
        0,
        1.0,
        1.0,
    ),
    ("inner create-turtles one tick", "ran", 4, 4.0, 0.0),
    (
        "inner ask turtles with [ one = 1 ] [ set told told + 1 ] tick",
        "stopped",
        0,
        1.0,
        2.0,
    ),
    (
        "inner set told count turtles with [ one = 1 ] tick",
        "stopped",
        0,
        1.0,
        2.0,
    ),
    (
        "inner set told sum [ one ] of turtles tick",
        "stopped",
        0,
        1.0,
        2.0,
    ),
    ("ask turtles [ fine ] inner tick", "stopped", 0, 1.0, 2.0),
    ("if one = 1 [ inner ] tick", "stopped", 0, 1.0, 0.0),
    ("repeat 2 [ inner fine ] tick", "ran", 4, 4.0, 8.0),
    ("repeat 2 [ fine inner ] tick", "stopped", 0, 1.0, 2.0),
    (
        "while [ ticks < 2 and one = 1 ] [ inner tick ]",
        "stopped",
        0,
        2.0,
        0.0,
    ),
    (
        "loop [ inner tick if one = 1 and ticks > 2 [ stop ] ]",
        "stopped",
        0,
        3.0,
        0.0,
    ),
    ("runs [ -> inner ] inner tick", "stopped", 0, 1.0, 1.0),
    (
        "runs-asking [ -> inner ] inner tick",
        "stopped",
        0,
        1.0,
        1.0,
    ),
    ("run [ -> inner fine ] tick", "ran", 4, 4.0, 4.0),
    ("run [ -> fine inner ] tick", "stopped", 0, 1.0, 1.0),
    ("run [ -> inner set told one ] tick", "ran", 4, 4.0, 1.0),
    (
        "foreach [ 1 2 ] [ x -> if x = 1 [ inner ] if x = 2 [ fine ] ] tick",
        "ran",
        4,
        4.0,
        4.0,
    ),
    (
        r#"carefully [ error "no" ] [ inner fine ] tick"#,
        "ran",
        4,
        4.0,
        4.0,
    ),
    ("carefully [ inner fine ] [ ] tick", "ran", 4, 4.0, 4.0),
    ("inner tick setup tick", "ran", 4, 1.0, 0.0),
    ("inner go tick", "stopped", 1, 3.0, 0.0),
    ("runs stopping fine tick", "ran", 4, 4.0, 4.0),
    ("runs [ -> stop ] set told one tick", "ran", 4, 4.0, 1.0),
    ("loops fine", "ran", 4, 0.0, 4.0),
    (r#"inner run "stop" tick"#, "stopped", 0, 0.0, 0.0),
    ("ask turtles [ run [ -> stop ] ] tick", "ran", 4, 4.0, 0.0),
    (
        "ask turtles [ foreach [ 1 ] [ x -> stop ] ] tick",
        "ran",
        4,
        4.0,
        0.0,
    ),
    (
        "refused tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    (
        "refused-below tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        10.0,
    ),
    (
        "if true [ runs-asking [ -> stop ] tick ] tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    (
        "if true [ refused tick ] tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    (
        r#"run "refused" tick"#,
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    ("carefully [ refused ] [ tick ] tick", "ran", 4, 4.0, 4.0),
    (
        "run [ -> refused tick ] tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    (
        "refused fine tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    (
        "fine refused tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        1.0,
    ),
    (
        "repeat 2 [ refused ] tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    ("anon-in-text tick", "stopped", 0, 0.0, 0.0),
    ("anon-in-text-below tick", "stopped", 0, 0.0, 0.0),
    ("anon-run-in-text tick", "stopped", 0, 0.0, 0.0),
    (
        r#"run "foreach [ 1 ] [ x -> stop ]" tick"#,
        "stopped",
        0,
        0.0,
        0.0,
    ),
    (
        r#"run "foreach [ 1 ] [ x -> stop ] tick" tick"#,
        "stopped",
        0,
        0.0,
        0.0,
    ),
    (r#"run "run [ -> stop ]" tick"#, "stopped", 0, 0.0, 0.0),
    (
        r#"if true [ run "run [ -> stop ]" tick ] tick"#,
        "stopped",
        0,
        0.0,
        0.0,
    ),
    (r#"run "stop" tick"#, "stopped", 0, 0.0, 0.0),
    (r#"run [ -> run "stop" ] tick"#, "stopped", 0, 1.0, 0.0),
    (r#"run [ -> run "stop" tick ] tick"#, "stopped", 0, 1.0, 0.0),
    (
        r#"foreach [ 1 2 ] [ x -> run "stop" tick ] tick"#,
        "stopped",
        0,
        1.0,
        0.0,
    ),
    (r#"runs [ -> run "stop" ] tick"#, "stopped", 0, 1.0, 1.0),
    (
        "if true [ stops-by-text tick ] tick",
        "stopped",
        0,
        0.0,
        0.0,
    ),
    ("run [ -> stops-by-text tick ] tick", "stopped", 0, 1.0, 0.0),
    ("outer stops-by-text tick", "stopped", 0, 1.0, 0.0),
    (r#"run "inner" tick"#, "ran", 4, 4.0, 0.0),
    (r#"run "stops-by-text" tick"#, "stopped", 0, 0.0, 0.0),
    ("carefully [ stops-by-text ] [ ] tick", "ran", 4, 4.0, 0.0),
    (
        "refused set told told + 100 tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    (
        "refused set told told + 100",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    (
        "refused if true [ set told told + 100 ] tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    (
        "refused ask turtles [ set told told + 100 ] tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    (
        "refused",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    (
        "refused-fine tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        11.0,
    ),
    (
        "refused-if tick",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        110.0,
    ),
    (
        "let x 5 refused set told x",
        "this code can't be run by a turtle, only by the observer",
        0,
        0.0,
        0.0,
    ),
    ("lambda-text", "stopped", 0, 0.0, 1.0),
    ("lambda-text tick", "stopped", 0, 1.0, 1.0),
    ("lambda-text-below tick", "stopped", 0, 1.0, 11.0),
    ("foreach-text", "stopped", 0, 0.0, 1.0),
    ("foreach-text tick", "stopped", 0, 1.0, 1.0),
    ("careful-text tick", "ran", 4, 4.0, 4.0),
    ("asking-text tick", "ran", 4, 4.0, 4.0),
    ("lambda-text fine tick", "stopped", 0, 1.0, 2.0),
    ("lambda-text set told one tick", "stopped", 0, 1.0, 1.0),
    (r#"lambda-text run "tick" tick"#, "stopped", 0, 2.0, 1.0),
    (
        r#"runs [ -> run "stop" ] fine tick"#,
        "stopped",
        0,
        1.0,
        2.0,
    ),
    (r#"run [ -> run "stop" ] fine tick"#, "stopped", 0, 1.0, 1.0),
    (
        r#"run [ -> run "stop" ] set told one tick"#,
        "stopped",
        0,
        1.0,
        1.0,
    ),
    (
        r#"carefully [ run [ -> run "stop" ] ] [ ] tick"#,
        "ran",
        4,
        4.0,
        0.0,
    ),
    ("carefully [ lambda-text ] [ ] tick", "ran", 4, 4.0, 4.0),
    (
        "with-local-randomness [ lambda-text ] tick",
        "ran",
        4,
        4.0,
        4.0,
    ),
    (
        "without-interruption [ lambda-text ] tick",
        "ran",
        4,
        4.0,
        4.0,
    ),
    (
        r#"ask turtles [ run [ -> run "stop" ] ] tick"#,
        "ran",
        4,
        4.0,
        0.0,
    ),
    ("if true [ lambda-text ] tick", "stopped", 0, 1.0, 1.0),
    (r#"run "lambda-text" tick"#, "stopped", 0, 1.0, 1.0),
    (r#"run "lambda-text tick" tick"#, "stopped", 0, 2.0, 1.0),
    (
        r#"run "run [ -> run \"stop\" ] tick" tick"#,
        "stopped",
        0,
        2.0,
        0.0,
    ),
    ("set told rep-text tick", "stopped", 0, 1.0, 1.0),
    ("if rep-text = 1 [ tick ]", "stopped", 0, 1.0, 0.0),
    ("ask turtles [ set told rep-text ] tick", "ran", 4, 4.0, 1.0),
    (
        r#"carefully [ error "x" ] [ run [ -> run "stop" ] ] tick"#,
        "stopped",
        0,
        1.0,
        0.0,
    ),
    (
        r#"carefully [ error "x" ] [ lambda-text ] tick"#,
        "stopped",
        0,
        1.0,
        1.0,
    ),
    (
        "carefully [ set told rep-text ] [ ] tick",
        "ran",
        4,
        4.0,
        1.0,
    ),
    ("set told rep-text fine tick", "stopped", 0, 1.0, 2.0),
];

#[test]
fn recorded_answers() {
    let mut failures = Vec::new();
    // As they are, and with commands around them that have no say in whether the job stops.
    let around = |commands: &&str| {
        let shown = "ask turtles [ set color red if color = red [ set size 2 ] ]";
        let quiet = "let around 5 set around around + count turtles if around < 0 [ stop ]";
        format!("{quiet} {shown} {commands}")
    };
    for (commands, end, times, ticks, told) in CASES
        .iter()
        .map(|c| (c.0.to_owned(), c.1, c.2, c.3, c.4))
        .chain(CASES.iter().map(|c| (around(&c.0), c.1, c.2, c.3, c.4)))
    {
        let mut m = blank(CODE);
        m.run("setup").unwrap();
        let (mut ran, mut last) = (0, "ran".to_owned());
        while ran < 4 && last == "ran" {
            last = match m.run(&commands) {
                Ok(false) => "ran".into(),
                Ok(true) => "stopped".into(),
                Err(e) => e.to_string(),
            };
            ran += u32::from(last == "ran");
        }
        let mut number = |name| match m.report(name) {
            Ok(Value::Number(n)) => n,
            other => panic!("{commands}: {name} is {other:?}"),
        };
        let native = (&*last, ran, number("ticks"), number("told"));
        let netlogo = (end, times, ticks, told);
        if native != netlogo {
            failures.push(format!(
                "{commands}\n   NetLogo: {netlogo:?}\n   native:  {native:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        2 * CASES.len(),
        failures.join("\n")
    );
}
