//! The local variables an `ask-concurrent` defines (`let`) in NetLogo 7.0.4: each agent has its
//! own, though the agents take turns in the same code (a `while` that counts with one runs for
//! each agent), while the variables of the code around are shared by all. A local an agent
//! defines is seen by the agents it asks in turn, as it is when they start.
//! Every answer is NetLogo 7.0.4's, recorded by running the same program through its bridge, so
//! no NetLogo is needed here. Each case is the model's code, the commands run (after
//! `random-seed 7`), and what they left: the global `lg` and then the generator's next
//! draw (`random 2147483647`), `|` between, and the error the commands ended in, if any.

mod common;

use common::blank;
use logos_engine_native::Value;

/// (name, code, commands, what they left, the error).
const CASES: &[(&str, &str, &str, &str, Option<&str>)] = &[
    (
        r####"while-draws-1"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 2 ] [ set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 1 t set lg lput "END" lg"####,
        r####"[51 57 END] | 1938136779"####,
        None,
    ),
    (
        r####"repeat-draws-1"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ repeat 2 [ set lg lput random 100 lg ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 1 t set lg lput "END" lg"####,
        r####"[51 57 END] | 1938136779"####,
        None,
    ),
    (
        r####"while-noloop-draws-1"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set lg lput random 100 lg set lg lput random 100 lg ]
end
"####,
        r####"random-seed 7 set lg [] crt 1 t set lg lput "END" lg"####,
        r####"[51 57 END] | 1938136779"####,
        None,
    ),
    (
        r####"while3-draws-1"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 3 ] [ set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 1 t set lg lput "END" lg"####,
        r####"[51 57 15 END] | 566918074"####,
        None,
    ),
    (
        r####"while-cond-draw-1"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ random 3 > 0 and i < 4 ] [ set lg lput i lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 1 t set lg lput "END" lg"####,
        r####"[END] | 1836187309"####,
        None,
    ),
    (
        r####"while-var-1"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set v 0 while [ v < 2 ] [ set lg lput (list who random 100) lg set v v + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 1 t set lg lput "END" lg"####,
        r####"[[0 51] [0 57] END] | 1938136779"####,
        None,
    ),
    (
        r####"foreach-draws-1"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ foreach [1 2] [ x -> set lg lput random 100 lg ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 1 t set lg lput "END" lg"####,
        r####"[51 57 END] | 1938136779"####,
        None,
    ),
    (
        r####"loop-report-1"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 loop [ if i = 2 [ stop ] set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 1 t set lg lput "END" lg"####,
        r####"[51 57] | 1938136779"####,
        Some(
            r####"bridge returned an error: this code can't be run by a turtle, only by the observer (code 1002)"####,
        ),
    ),
    (
        r####"while-nested-1"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 2 ] [ let j 0 while [ j < 2 ] [ set lg lput random 100 lg set j j + 1 ] set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 1 t set lg lput "END" lg"####,
        r####"[51 57 15 4 END] | 731996826"####,
        None,
    ),
    (
        r####"while-stmt-between-1"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set lg lput random 100 lg let i 0 while [ i < 2 ] [ set i i + 1 ] set lg lput random 100 lg ]
end
"####,
        r####"random-seed 7 set lg [] crt 1 t set lg lput "END" lg"####,
        r####"[51 57 END] | 1938136779"####,
        None,
    ),
    (
        r####"while-draws-2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 2 ] [ set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[99 86 7 92 END] | 527288848"####,
        None,
    ),
    (
        r####"repeat-draws-2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ repeat 2 [ set lg lput random 100 lg ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[99 86 7 92 END] | 527288848"####,
        None,
    ),
    (
        r####"while-noloop-draws-2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set lg lput random 100 lg set lg lput random 100 lg ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[99 86 7 92 END] | 527288848"####,
        None,
    ),
    (
        r####"while3-draws-2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 3 ] [ set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[99 86 7 92 47 73 END] | 1141823963"####,
        None,
    ),
    (
        r####"while-cond-draw-2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ random 3 > 0 and i < 4 ] [ set lg lput i lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[0 END] | 61980988"####,
        None,
    ),
    (
        r####"while-var-2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set v 0 while [ v < 2 ] [ set lg lput (list who random 100) lg set v v + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[[0 99] [1 86] [0 7] [1 92] END] | 527288848"####,
        None,
    ),
    (
        r####"foreach-draws-2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ foreach [1 2] [ x -> set lg lput random 100 lg ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[99 86 7 92 END] | 527288848"####,
        None,
    ),
    (
        r####"loop-report-2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 loop [ if i = 2 [ stop ] set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[99 86 7 92] | 527288848"####,
        Some(
            r####"bridge returned an error: this code can't be run by a turtle, only by the observer (code 1002)"####,
        ),
    ),
    (
        r####"while-nested-2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 2 ] [ let j 0 while [ j < 2 ] [ set lg lput random 100 lg set j j + 1 ] set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[99 86 7 92 47 73 47 62 END] | 1162522993"####,
        None,
    ),
    (
        r####"while-stmt-between-2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set lg lput random 100 lg let i 0 while [ i < 2 ] [ set i i + 1 ] set lg lput random 100 lg ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[99 86 7 92 END] | 527288848"####,
        None,
    ),
    (
        r####"while-draws-3"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 2 ] [ set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[4 99 92 41 4 43 END] | 488040222"####,
        None,
    ),
    (
        r####"repeat-draws-3"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ repeat 2 [ set lg lput random 100 lg ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[4 99 92 41 4 43 END] | 488040222"####,
        None,
    ),
    (
        r####"while-noloop-draws-3"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set lg lput random 100 lg set lg lput random 100 lg ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[4 99 92 41 4 43 END] | 488040222"####,
        None,
    ),
    (
        r####"while3-draws-3"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 3 ] [ set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[4 99 92 41 4 43 28 35 68 END] | 1731308006"####,
        None,
    ),
    (
        r####"while-cond-draw-3"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ random 3 > 0 and i < 4 ] [ set lg lput i lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[0 0 0 1 2 3 END] | 1731308006"####,
        None,
    ),
    (
        r####"while-var-3"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set v 0 while [ v < 2 ] [ set lg lput (list who random 100) lg set v v + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[[2 4] [1 99] [0 92] [2 41] [1 4] [0 43] END] | 488040222"####,
        None,
    ),
    (
        r####"foreach-draws-3"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ foreach [1 2] [ x -> set lg lput random 100 lg ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[4 99 92 41 4 43 END] | 488040222"####,
        None,
    ),
    (
        r####"loop-report-3"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 loop [ if i = 2 [ stop ] set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[4 99 92 41 4 43] | 488040222"####,
        Some(
            r####"bridge returned an error: this code can't be run by a turtle, only by the observer (code 1002)"####,
        ),
    ),
    (
        r####"while-nested-3"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 2 ] [ let j 0 while [ j < 2 ] [ set lg lput random 100 lg set j j + 1 ] set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[4 99 92 41 4 43 28 35 68 27 79 18 END] | 1659454347"####,
        None,
    ),
    (
        r####"while-stmt-between-3"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set lg lput random 100 lg let i 0 while [ i < 2 ] [ set i i + 1 ] set lg lput random 100 lg ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[4 99 92 41 4 43 END] | 488040222"####,
        None,
    ),
    (
        r####"while-draws-5"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 2 ] [ set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 5 t set lg lput "END" lg"####,
        r####"[41 4 43 28 35 68 27 79 18 99 END] | 1790520546"####,
        None,
    ),
    (
        r####"repeat-draws-5"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ repeat 2 [ set lg lput random 100 lg ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 5 t set lg lput "END" lg"####,
        r####"[41 4 43 28 35 68 27 79 18 99 END] | 1790520546"####,
        None,
    ),
    (
        r####"while-noloop-draws-5"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set lg lput random 100 lg set lg lput random 100 lg ]
end
"####,
        r####"random-seed 7 set lg [] crt 5 t set lg lput "END" lg"####,
        r####"[41 4 43 28 35 68 27 79 18 99 END] | 1790520546"####,
        None,
    ),
    (
        r####"while3-draws-5"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 3 ] [ set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 5 t set lg lput "END" lg"####,
        r####"[41 4 43 28 35 68 27 79 18 99 28 31 0 22 93 END] | 1362918812"####,
        None,
    ),
    (
        r####"while-cond-draw-5"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ random 3 > 0 and i < 4 ] [ set lg lput i lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 5 t set lg lput "END" lg"####,
        r####"[0 0 0 1 1 2 3 END] | 1719192045"####,
        None,
    ),
    (
        r####"while-var-5"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set v 0 while [ v < 2 ] [ set lg lput (list who random 100) lg set v v + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 5 t set lg lput "END" lg"####,
        r####"[[4 41] [2 4] [3 43] [1 28] [0 35] [4 68] [2 27] [3 79] [1 18] [0 99] END] | 1790520546"####,
        None,
    ),
    (
        r####"foreach-draws-5"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ foreach [1 2] [ x -> set lg lput random 100 lg ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 5 t set lg lput "END" lg"####,
        r####"[41 4 43 28 35 68 27 79 18 99 END] | 1790520546"####,
        None,
    ),
    (
        r####"loop-report-5"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 loop [ if i = 2 [ stop ] set lg lput random 100 lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 5 t set lg lput "END" lg"####,
        r####"[41 4 43 28 35 68 27 79 18 99] | 1790520546"####,
        Some(
            r####"bridge returned an error: this code can't be run by a turtle, only by the observer (code 1002)"####,
        ),
    ),
    (
        r####"while-nested-5"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 2 ] [ let j 0 while [ j < 2 ] [ set lg lput random 100 lg set j j + 1 ] set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 5 t set lg lput "END" lg"####,
        r####"[41 4 43 28 35 68 27 79 18 99 28 31 0 22 93 56 91 47 91 77 END] | 1843174386"####,
        None,
    ),
    (
        r####"while-stmt-between-5"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ set lg lput random 100 lg let i 0 while [ i < 2 ] [ set i i + 1 ] set lg lput random 100 lg ]
end
"####,
        r####"random-seed 7 set lg [] crt 5 t set lg lput "END" lg"####,
        r####"[41 4 43 28 35 68 27 79 18 99 END] | 1790520546"####,
        None,
    ),
    (
        r####"outer-local-set"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  let c 0 ask-concurrent turtles [ set c c + 1 set lg lput c lg ] set lg lput (word "c=" c) lg
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[1 2 3 c=3 END] | 566918074"####,
        None,
    ),
    (
        r####"outer-local-set2"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  let c 0 ask-concurrent turtles [ set c c + 1 set v c set lg lput c lg set c c + 10 set lg lput c lg ] set lg lput (word "c=" c) lg
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[3 3 3 13 23 33 c=33 END] | 566918074"####,
        None,
    ),
    (
        r####"inner-let"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i who set lg lput i lg set lg lput i lg ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[2 1 0 2 1 0 END] | 566918074"####,
        None,
    ),
    (
        r####"inner-let-shared"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 set lg lput i lg set i i + 1 + who set lg lput i lg set lg lput i lg ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[0 0 0 3 2 1 3 2 1 END] | 566918074"####,
        None,
    ),
    (
        r####"let-in-while"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let i 0 while [ i < 2 ] [ set lg lput i lg set i i + 1 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[0 0 0 1 1 1 END] | 566918074"####,
        None,
    ),
    (
        r####"let-in-repeat"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let j who repeat 2 [ set lg lput j lg set j j + 10 ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[2 1 0 12 11 10 END] | 566918074"####,
        None,
    ),
    (
        r####"let-in-proc-called"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ w ]
end
to w
  let k who
  set lg lput k lg
  set lg lput k lg
  set k k + 100
  set lg lput k lg
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[2 1 0 2 1 0 102 101 100 END] | 566918074"####,
        None,
    ),
    (
        r####"nested-ac-let"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ let a who set lg lput a lg ask-concurrent turtles with [ who > 0 ] [ let b who set lg lput (list a b) lg set lg lput (list a b) lg ] ]
end
"####,
        r####"random-seed 7 set lg [] crt 2 t set lg lput "END" lg"####,
        r####"[0 1 [0 1] [1 1] [0 1] [1 1] END] | 1460097696"####,
        None,
    ),
    (
        r####"proc-input"####,
        r####"globals [ lg ]
turtles-own [ v ]
to t
  ask-concurrent turtles [ w2 who ]
end
to w2 [ q ]
  set lg lput q lg
  set q q + 10
  set lg lput q lg
end
"####,
        r####"random-seed 7 set lg [] crt 3 t set lg lput "END" lg"####,
        r####"[2 1 0 12 11 10 END] | 566918074"####,
        None,
    ),
];

#[test]
fn locals_of_ask_concurrent_are_each_agents_own() {
    let mut failures = Vec::new();
    for (name, code, commands, want, err) in CASES {
        let mut m = blank(code);
        let ran = m.run(commands);
        let got_err = ran.err().map(|e| e.to_string());
        let got_err = got_err.as_deref();
        let got = match m.report(r#"(word lg " | " random 2147483647)"#) {
            Ok(Value::String(s)) => s.to_string(),
            other => panic!("{name}: the answer is {other:?}"),
        };
        let err = err.map(|e| {
            e.trim_start_matches("bridge returned an error: ")
                .trim_end_matches(" (code 1002)")
        });
        if got != *want || got_err != err {
            failures.push(format!(
                "{name}\n   NetLogo: {want} {err:?}\n   native:  {got} {got_err:?}"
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

/// A `while` around one step of a constant takes the turns it takes when the distance is
/// worked out, or when the condition isn't one variable against a number.
#[test]
fn a_step_in_a_while_is_one_turn() {
    let arrivals = |condition: &str, step: &str| {
        let mut m = blank(&format!(
            "globals [ lg one ]
turtles-own [ left-to-go ]
to setup
  clear-all
  set lg []
  set one 1
  ask patches with [ pycor = 0 ] [ ask patch-at 0 (random world-height) [ set pcolor red ] ]
  ask patches with [ pycor = 0 ] [ sprout 1 [ set heading 0 set left-to-go 9 ] ]
end
to check
  ask-concurrent turtles [
    while [ {condition} ] [ {step} ]
    set lg lput (list who ycor random 1000) lg
    set pcolor black
    set left-to-go left-to-go - 1
    if who = 3 [ ask one-of other turtles [ die ] ]
    while [ left-to-go > 5 ] [ bk 1 set left-to-go left-to-go - 1 ]
  ]
  set lg lput random 1000 lg
end"
        ));
        m.run("random-seed 5 setup").unwrap();
        let ran = m.run("check").map_err(|e| e.to_string());
        format!("{ran:?} {:?}", m.report("lg").unwrap())
    };
    for condition in ["pcolor != red", "0 = pcolor", "ycor < 1.25"] {
        for (constant, worked_out) in [("fd 1", "fd one"), ("bk 0.5", "bk one / 2")] {
            let expected = arrivals(&format!("({condition}) and true"), worked_out);
            assert_eq!(arrivals(condition, constant), expected);
            assert_eq!(arrivals(condition, worked_out), expected);
        }
    }
}

/// `fd` and `bk` of more than one take a turn for each step, however the steps are written: the
/// turtles arrive in the same order, in a world with edges too, where `fd` ends with the turn
/// in which it can't go on.
#[test]
fn each_step_of_fd_is_a_turn() {
    let arrivals = |walk: &str, wraps: bool| {
        let code = format!(
            "globals [ lg ]
to setup
  clear-all
  set lg []
  create-turtles 30 [ setxy random-xcor random-ycor set heading random 8 * 45 ]
end
to check
  ask-concurrent turtles [
    let far 2 + who mod 5
    {walk}
    set lg lput (list who xcor ycor random 1000) lg
    if who mod 7 = 3 [ ask one-of other turtles [ die ] ]
    rt random 90
    fd 1.5
    set lg lput who lg
    ask-concurrent turtles-here [ fd 3 set lg lput (- who) lg ]
  ]
  set lg lput random 1000 lg
end"
        );
        let interface = logos_engine_native::Interface {
            globals: Vec::new(),
            plots: Vec::new(),
        };
        let world = logos_engine_native::Topology::new((-6, 8), (-5, 5), wraps, wraps).unwrap();
        let mut m =
            logos_engine_native::Model::new(common::language(), &[&code], &interface, world, 0)
                .unwrap();
        m.run("random-seed 5 setup").unwrap();
        let ran = m.run("check").map_err(|e| e.to_string());
        format!("{ran:?} {:?}", m.report("lg").unwrap())
    };
    for (whole, by_steps) in [
        ("fd far", "repeat far [ fd 1 ]"),
        ("bk far", "repeat far [ bk 1 ]"),
        ("fd far + 0.25", "repeat far [ fd 1 ] fd 0.25"),
        ("fd 0 - far", "repeat far [ bk 1 ]"),
    ] {
        assert_eq!(arrivals(whole, true), arrivals(by_steps, true), "{whole}");
    }
    // As many steps as there is room for, and the turn that finds there is no more.
    let to_the_edge = "while [ can-move? 1 ] [ fd 1 ] fd 0";
    assert_eq!(arrivals("fd 40", false), arrivals(to_the_edge, false));
}
