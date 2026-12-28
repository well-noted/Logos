//! `stop` in the commands given to `run` as text, against NetLogo 7.0.4. It isn't the `stop` of
//! a procedure: it unwinds past procedure calls, `if`, `ifelse`, `repeat` and `while`, and past
//! the text itself, up to the nearest of the commands of an `ask` (and of `hatch`, `sprout`,
//! `create-turtles` and `ask-concurrent`, which end for that agent only), an anonymous
//! command being run (so, one place of a `foreach`), `carefully`'s commands (not its handler),
//! `with-local-randomness`, `without-interruption`, a reporter procedure (which then fails to
//! report) or, with nothing of these in the way, the whole command, which ends without an
//! error.
//! Every answer is NetLogo 7.0.4's, recorded by running the same program through its bridge, so
//! no NetLogo is needed here. Each case is the model's code, the commands run (the procedure
//! `t` among them), and the global `lg` as the commands left it, the marks the code logged
//! joined by `,`, with the error the commands ended in, if any.

mod common;

use common::blank;
use logos_engine_native::Value;

/// (name, code, commands, `lg` as it was left, the error).
const CASES: &[(&str, &str, &str, &str, Option<&str>)] = &[
    (
        r####"plain"####,
        r####"globals [ lg ]
to t
  run "stop" set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"if"####,
        r####"globals [ lg ]
to t
  if true [ run "stop" ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"repeat"####,
        r####"globals [ lg ]
to t
  repeat 2 [ run "stop" set lg lput "R" lg ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"ask"####,
        r####"globals [ lg ]
to t
  ask turtles [ run "stop" set lg lput "T" lg ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"foreach"####,
        r####"globals [ lg ]
to t
  foreach [1 2] [ x -> run "stop" set lg lput "F" lg ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"carefully"####,
        r####"globals [ lg ]
to t
  carefully [ run "stop" set lg lput "C" lg ] [ ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"wlr"####,
        r####"globals [ lg ]
to t
  with-local-randomness [ run "stop" set lg lput "W" lg ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"woi"####,
        r####"globals [ lg ]
to t
  without-interruption [ run "stop" set lg lput "W" lg ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"nested-run"####,
        r####"globals [ lg ]
to t
  run "run \"stop\"" set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"two-stmts"####,
        r####"globals [ lg ]
to t
  run "set lg lput \"X\" lg stop set lg lput \"Y\" lg" set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"X"####,
        None,
    ),
    (
        r####"anon-in-text"####,
        r####"globals [ lg ]
to t
  let c [ -> stop ] run "run c" set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"ask-ask"####,
        r####"globals [ lg ]
to t
  ask turtles [ ask other turtles [ run "stop" set lg lput "I" lg ] set lg lput "O" lg ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"O,O,A,B"####,
        None,
    ),
    (
        r####"ask-patches"####,
        r####"globals [ lg ]
to t
  ask patches [ run "stop" set lg lput "P" lg ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"runtext-var"####,
        r####"globals [ lg ]
to t
  let s "stop" run s set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"run-in-lambda-run"####,
        r####"globals [ lg ]
to t
  let c [ -> run "stop" set lg lput "L" lg ] run c set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"foreach-ask"####,
        r####"globals [ lg ]
to t
  foreach [1 2] [ x -> ask turtles [ run "stop" set lg lput "Q" lg ] set lg lput "E" lg ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"E,E,A,B"####,
        None,
    ),
    (
        r####"ifelse"####,
        r####"globals [ lg ]
to t
  ifelse true [ run "stop" ] [ ] set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"star-w-input"####,
        r####"globals [ lg ]
to t
  run "stop" set lg lput "A" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"toplevel"####,
        r####"globals [ lg ]
"####,
        r####"set lg [] set lg lput "1" lg run "stop" set lg lput "2" lg"####,
        r####"1"####,
        None,
    ),
    (
        r####"toplevel-in-ask"####,
        r####"globals [ lg ]
"####,
        r####"set lg [] crt 2 ask turtles [ run "stop" set lg lput "T" lg ] set lg lput "2" lg"####,
        r####"2"####,
        None,
    ),
    (
        r####"in-reporter"####,
        r####"globals [ lg ]
to-report r
 run "stop"
 report 1
end
"####,
        r####"set lg [] set lg lput r lg"####,
        r####""####,
        Some(
            r####"bridge returned an error: the R procedure failed to report a result (code 1002)"####,
        ),
    ),
    (
        r####"runresult-stop"####,
        r####"globals [ lg ]
"####,
        r####"set lg [] set lg lput runresult "stop" lg"####,
        r####""####,
        Some(r####"bridge returned an error: Expected reporter. (code 1002)"####),
    ),
    (
        r####"foreach-iter"####,
        r####"globals [ lg ]
to t
  foreach [1 2] [ x -> set lg lput "F" lg run "stop" set lg lput "G" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"F,F,A,B"####,
        None,
    ),
    (
        r####"foreach-closure-var"####,
        r####"globals [ lg ]
to t
  let c [ x -> set lg lput "F" lg run "stop" set lg lput "G" lg ] foreach [1 2] c set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"F,F,A,B"####,
        None,
    ),
    (
        r####"run-closure"####,
        r####"globals [ lg ]
to t
  let c [ -> set lg lput "F" lg run "stop" set lg lput "G" lg ] run c set lg lput "H" lg set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"F,H,A,B"####,
        None,
    ),
    (
        r####"run-closure-twice"####,
        r####"globals [ lg ]
to t
  let c [ -> set lg lput "F" lg run "stop" set lg lput "G" lg ] run c run c set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"F,F,A,B"####,
        None,
    ),
    (
        r####"call-proc"####,
        r####"globals [ lg ]
to t
  u set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"call-proc-in-ask"####,
        r####"globals [ lg ]
to t
  ask turtles [ u set lg lput "T" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"hatch"####,
        r####"globals [ lg ]
to t
  ask turtle 0 [ hatch 1 [ run "stop" set lg lput "H" lg ] set lg lput "T" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"T,A,B"####,
        None,
    ),
    (
        r####"create-turtles"####,
        r####"globals [ lg ]
to t
  create-turtles 1 [ run "stop" set lg lput "H" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"sprout"####,
        r####"globals [ lg ]
to t
  ask patch 0 0 [ sprout 1 [ run "stop" set lg lput "H" lg ] set lg lput "P" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"P,A,B"####,
        None,
    ),
    (
        r####"ask-conc"####,
        r####"globals [ lg ]
to t
  ask-concurrent turtles [ run "stop" set lg lput "H" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"every"####,
        r####"globals [ lg ]
to t
  every 0 [ run "stop" set lg lput "H" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"while"####,
        r####"globals [ lg ]
to t
  let i 0 while [ i < 2 ] [ set i i + 1 run "stop" set lg lput "W" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"nested-ask-proc"####,
        r####"globals [ lg ]
to t
  ask turtles [ ask other turtles [ u ] set lg lput "O" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"O,O,A,B"####,
        None,
    ),
    (
        r####"ifelse-value-r"####,
        r####"globals [ lg ]
to t
  let z ifelse-value true [ 1 ] [ 2 ] run "stop" set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"ask-turtle0"####,
        r####"globals [ lg ]
to t
  ask turtle 0 [ run "stop" set lg lput "T" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"in-run-text-ask"####,
        r####"globals [ lg ]
to t
  run "ask turtles [ stop ]" set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"run-text-with-ask-stop"####,
        r####"globals [ lg ]
to t
  run "ask turtles [ run \"stop\" ] set lg lput \"K\" lg" set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"K,A,B"####,
        None,
    ),
    (
        r####"run-closure-in-ask"####,
        r####"globals [ lg ]
to t
  let c [ -> run "stop" set lg lput "G" lg ] ask turtles [ run c set lg lput "T" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"T,T,A,B"####,
        None,
    ),
    (
        r####"closure-arg-call"####,
        r####"globals [ lg ]
to t
  v [ -> run "stop" set lg lput "G" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"V,A,B"####,
        None,
    ),
    (
        r####"wlr-then"####,
        r####"globals [ lg ]
to t
  with-local-randomness [ run "stop" ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"carefully-handler"####,
        r####"globals [ lg ]
to t
  carefully [ error "x" ] [ run "stop" set lg lput "H" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"ask-in-closure-run"####,
        r####"globals [ lg ]
to t
  let c [ -> ask turtles [ run "stop" set lg lput "T" lg ] set lg lput "S" lg ] run c set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"S,A,B"####,
        None,
    ),
    (
        r####"stop-in-text-then-error"####,
        r####"globals [ lg ]
to t
  run "stop error \"zz\"" set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
to v [ c ]
  run c set lg lput "V" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"reporter-proc"####,
        r####"globals [ lg ]
to-report r
 run "stop"
 report 1
end
"####,
        r####"set lg [] carefully [ set lg lput r lg ] [ set lg lput error-message lg ] set lg lput "B" lg"####,
        r####"the R procedure failed to report a result,B"####,
        None,
    ),
    (
        r####"reporter-proc-after"####,
        r####"globals [ lg ]
to-report r
 run "stop"
 report 1
end
"####,
        r####"set lg [] crt 1 ask turtles [ carefully [ let z r ] [ set lg lput error-message lg ] ] set lg lput "B" lg"####,
        r####"the R procedure failed to report a result,B"####,
        None,
    ),
    (
        r####"toplevel-ask"####,
        r####"globals [ lg ]
"####,
        r####"set lg [] crt 2 ask turtles [ run "stop" set lg lput "T" lg ] set lg lput "2" lg"####,
        r####"2"####,
        None,
    ),
    (
        r####"toplevel-nested"####,
        r####"globals [ lg ]
to u
 run "stop"
 set lg lput "U" lg
end
"####,
        r####"set lg [] u set lg lput "2" lg"####,
        r####""####,
        None,
    ),
    (
        r####"carefully-in-lambda"####,
        r####"globals [ lg ]
to t
  foreach [1 2] [ x -> carefully [ run "stop" set lg lput "C" lg ] [ ] set lg lput "Z" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"Z,Z,A,B"####,
        None,
    ),
    (
        r####"wlr-in-lambda"####,
        r####"globals [ lg ]
to t
  foreach [1 2] [ x -> with-local-randomness [ run "stop" set lg lput "C" lg ] set lg lput "Z" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"Z,Z,A,B"####,
        None,
    ),
    (
        r####"woi-in-lambda"####,
        r####"globals [ lg ]
to t
  foreach [1 2] [ x -> without-interruption [ run "stop" set lg lput "C" lg ] set lg lput "Z" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"Z,Z,A,B"####,
        None,
    ),
    (
        r####"ask-in-lambda"####,
        r####"globals [ lg ]
to t
  foreach [1 2] [ x -> ask turtles [ run "stop" set lg lput "C" lg ] set lg lput "Z" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"Z,Z,A,B"####,
        None,
    ),
    (
        r####"if-in-lambda"####,
        r####"globals [ lg ]
to t
  foreach [1 2] [ x -> if true [ run "stop" ] set lg lput "Z" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"nested-closure"####,
        r####"globals [ lg ]
to t
  let c [ -> let d [ -> run "stop" set lg lput "D" lg ] run d set lg lput "E" lg ] run c set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"E,A,B"####,
        None,
    ),
    (
        r####"proc-in-lambda"####,
        r####"globals [ lg ]
to t
  foreach [1 2] [ x -> u set lg lput "Z" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"carefully-err-after"####,
        r####"globals [ lg ]
to t
  carefully [ run "stop" ] [ set lg lput "H" lg ] set lg lput "Z" lg set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"Z,A,B"####,
        None,
    ),
    (
        r####"ask-then-error"####,
        r####"globals [ lg ]
to t
  carefully [ ask turtles [ run "stop" ] error "e" ] [ set lg lput "H" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"H,A,B"####,
        None,
    ),
    (
        r####"ifelse-stop"####,
        r####"globals [ lg ]
to t
  ifelse false [ ] [ run "stop" set lg lput "Z" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"ask-in-ask-proc"####,
        r####"globals [ lg ]
to t
  ask turtles [ ask turtles [ u set lg lput "I" lg ] set lg lput "O" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        Some(
            r####"bridge returned an error: Only the observer can ASK the set of all turtles. (code 1002)"####,
        ),
    ),
    (
        r####"hatch-proc"####,
        r####"globals [ lg ]
to t
  ask turtle 0 [ hatch 1 [ u set lg lput "H" lg ] set lg lput "T" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"T,A,B"####,
        None,
    ),
    (
        r####"foreach-two-lists"####,
        r####"globals [ lg ]
to t
  (foreach [1 2] [3 4] [ [x y] -> run "stop" set lg lput "F" lg ]) set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"map-reporter"####,
        r####"globals [ lg ]
to t
  let r map [ x -> runresult "x" ] [1 2] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####""####,
        Some(r####"bridge returned an error: Nothing named X has been defined. (code 1002)"####),
    ),
    (
        r####"repeat-in-ask"####,
        r####"globals [ lg ]
to t
  ask turtles [ repeat 2 [ run "stop" set lg lput "R" lg ] set lg lput "T" lg ] set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"A,B"####,
        None,
    ),
    (
        r####"run-with-args"####,
        r####"globals [ lg ]
to t
  let c [ x -> run "stop" set lg lput "G" lg ] (run c 1) set lg lput "Z" lg set lg lput "A" lg
end
to u
  run "stop" set lg lput "U" lg
end
"####,
        r####"set lg [] crt 2 t set lg lput "B" lg"####,
        r####"Z,A,B"####,
        None,
    ),
    (
        r####"while-true-bounded"####,
        r####"globals [ lg n ]
to t
  while [ true ] [ set n n + 1 if n > 100 [ error "ran on" ] run "stop" ]
  set lg lput "A" lg
end
"####,
        r####"set lg [] set n 0 crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
    (
        r####"loop-bounded"####,
        r####"globals [ lg n ]
to t
  loop [ set n n + 1 if n > 100 [ error "ran on" ] run "stop" ]
  set lg lput "A" lg
end
"####,
        r####"set lg [] set n 0 crt 2 t set lg lput "B" lg"####,
        r####""####,
        None,
    ),
];

#[test]
fn stop_in_run_text_ends_what_netlogo_ends() {
    let mut failures = Vec::new();
    for (name, code, commands, want, err) in CASES {
        let mut m = blank(code);
        let ran = m.run(commands);
        let got_err = ran.err().map(|e| e.to_string());
        let got_err = got_err.as_deref();
        let got = match m.report(r#"reduce [ [a b] -> (word a "," b) ] fput "" lg"#) {
            Ok(Value::String(s)) => s.trim_start_matches(',').to_string(),
            other => panic!("{name}: lg is {other:?}"),
        };
        let err = err.map(|e| {
            e.trim_start_matches("bridge returned an error: ")
                .trim_end_matches(" (code 1002)")
        });
        if got != *want || got_err != err {
            failures.push(format!(
                "{name}\n   NetLogo: [{want}] {err:?}\n   native:  [{got}] {got_err:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        CASES.len(),
        failures.join("\n")
    );
}
