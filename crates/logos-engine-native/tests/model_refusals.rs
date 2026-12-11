//! Code a model holds that NetLogo 7.0.4 refuses when it opens the model: turtle-only primitives
//! and variables in a patch block, observer-only ones in a turtle block, errors of folded
//! constants, types of literal inputs and of reporters and blocks that report one kind, `report`
//! outside a reporter. Each body is the code of `main`; the answer is NetLogo's compile error and
//! the text it points at (recorded by opening the same model through its bridge), or None when the
//! model opens.

mod common;

use common::blank_result;
use logos_engine_native::ModelError;

const HEAD: &str = r#"globals [ g1 g2 g3 g4 g5 ]
turtles-own [ a b m tgt ]
patches-own [ p q ]
links-own [ w ]
to setup [ n ]
  clear-all
  crt n [ set a random 10 ]
end
"#;

/// (main's body, NetLogo's error, the text of the code it points at).
const CASES: &[(&str, Option<&str>, Option<&str>)] = &[
    (
        r####"ask patches [ set g1 xcor ]"####,
        Some(r####"You can't use XCOR in a patch context, because XCOR is turtle-only."####),
        Some(r####"xcor"####),
    ),
    (
        r####"ask patches [ set xcor 1 ]"####,
        Some(r####"You can't use XCOR in a patch context, because XCOR is turtle-only."####),
        Some(r####"xcor"####),
    ),
    (
        r####"set g1 count patches with [ xcor > 0 ]"####,
        Some(r####"You can't use XCOR in a patch context, because XCOR is turtle-only."####),
        Some(r####"xcor"####),
    ),
    (
        r####"ask turtle 0 [ ask patch 0 0 [ clear-all ] ]"####,
        Some(
            r####"You can't use CLEAR-ALL in a turtle/patch/link context, because CLEAR-ALL is observer-only."####,
        ),
        Some(r####"clear-all"####),
    ),
    (
        r####"ask turtle 0 [ clear-patches ]"####,
        Some(
            r####"You can't use CLEAR-PATCHES in a turtle/patch/link context, because CLEAR-PATCHES is observer-only."####,
        ),
        Some(r####"clear-patches"####),
    ),
    (
        r####"ask patch 0 0 [ fd 1 set g1 pxcor ask patches [ set g2 pxcor ] set g1 link-length ]"####,
        Some(
            r####"You can't use LINK-LENGTH in a turtle context, because LINK-LENGTH is link-only."####,
        ),
        Some(r####"link-length"####),
    ),
    (
        r####"set g1 1 / 0"####,
        Some(r####"Division by zero."####),
        Some(r####"1 / 0"####),
    ),
    (
        r####"set g1 5 mod 0"####,
        Some(r####"Division by zero."####),
        Some(r####"5 mod 0"####),
    ),
    (
        r####"set g1 substring "abc" 1 5"####,
        Some(r####"5 is too big for abc, which is only of length 3."####),
        Some(r####"substring "abc" 1 5"####),
    ),
    (
        r####"set g1 substring "abc" 2 1"####,
        Some(r####"1 is less than 2."####),
        Some(r####"substring "abc" 2 1"####),
    ),
    (
        r####"set g1 item 7 []"####,
        Some(r####"Can't find element 7 of the list [], which is only of length 0."####),
        Some(r####"item 7 []"####),
    ),
    (
        r####"set g1 first """####,
        Some(r####"String is empty."####),
        Some(r####"first """####),
    ),
    (
        r####"set g1 remove-duplicates "str""####,
        Some(
            r####"REMOVE-DUPLICATES expected this input to be a list, but got a string instead"####,
        ),
        Some(r####""str""####),
    ),
    (
        r####"set g1 fput 1 "str""####,
        Some(r####"FPUT expected this input to be a list, but got a string instead"####),
        Some(r####""str""####),
    ),
    (
        r####"set g1 sort "str""####,
        Some(
            r####"SORT expected this input to be a list or agentset, but got a string instead"####,
        ),
        Some(r####""str""####),
    ),
    (
        r####"set g1 ln 0"####,
        Some(r####"Can't take logarithm of 0."####),
        Some(r####"ln 0"####),
    ),
    (
        r####"set g1 sqrt -1"####,
        Some(r####"The square root of -1 is an imaginary number."####),
        Some(r####"sqrt -1"####),
    ),
    (
        r####"set g1 bf """####,
        Some(r####"bf got an empty string as input."####),
        Some(r####"bf """####),
    ),
    (
        r####"set g1 count 0"####,
        Some(r####"COUNT expected this input to be an agentset, but got a number instead"####),
        Some(r####"0"####),
    ),
    (
        r####"ask 0 [ ]"####,
        Some(
            r####"ASK expected this input to be an agent or agentset, but got a number instead"####,
        ),
        Some(r####"0"####),
    ),
    (
        r####"set g1 up-to-n-of 1 5"####,
        Some(
            r####"UP-TO-N-OF expected this input to be a list or agentset, but got a number instead"####,
        ),
        Some(r####"5"####),
    ),
    (
        r####"set g1 up-to-n-of "a" turtles"####,
        Some(r####"UP-TO-N-OF expected this input to be a number, but got a string instead"####),
        Some(r####""a""####),
    ),
    (
        r####"set g1 count turtles with-max [ a > 3 ]"####,
        Some(
            r####"WITH-MAX expected this input to be a number block, but got a TRUE/FALSE block instead"####,
        ),
        Some(r####"[ a > 3 ]"####),
    ),
    (
        r####"set g1 count turtles with [ 5 ]"####,
        Some(
            r####"WITH expected this input to be a TRUE/FALSE block, but got a number block instead"####,
        ),
        Some(r####"[ 5 ]"####),
    ),
    (
        r####"if 5 [ ]"####,
        Some(r####"IF expected this input to be a TRUE/FALSE, but got a number instead"####),
        Some(r####"5"####),
    ),
    (
        r####"set g1 "a" + 1"####,
        Some(r####"+ expected this input to be a number, but got a string instead"####),
        Some(r####""a""####),
    ),
    (
        r####"set g1 count turtle 0"####,
        Some(r####"COUNT expected this input to be an agentset, but got a turtle instead"####),
        Some(r####"turtle 0"####),
    ),
    (
        r####"set g1 up-to-n-of 1 turtle 0"####,
        Some(
            r####"UP-TO-N-OF expected this input to be a list or agentset, but got a turtle instead"####,
        ),
        Some(r####"turtle 0"####),
    ),
    (
        r####"ask turtles [ report 1 ]"####,
        Some(r####"REPORT can only be used inside TO-REPORT."####),
        Some(r####"report 1"####),
    ),
    (r####"ask turtles [ fd 1 ]"####, None, None),
];

#[test]
fn a_model_netlogo_refuses_is_refused() {
    let mut wrong = Vec::new();
    for (body, want, at) in CASES {
        let code = format!(
            "{HEAD}to main
  {body}
end
"
        );
        let got = blank_result(&code).err();
        let (words, pointed) = match &got {
            None => (None, None),
            Some(e) => {
                let text = e.to_string();
                let words = text.split(" (at ").next().unwrap_or(&text).to_owned();
                let pointed = match e {
                    ModelError::Compile(logos_engine_native::compile::CompileError::Syntax(
                        errors,
                    )) => errors
                        .first()
                        .and_then(|x| code.get(x.span.clone()))
                        .map(str::to_owned),
                    _ => None,
                };
                (Some(words), pointed)
            }
        };
        if words.as_deref() != *want || (want.is_some() && pointed.as_deref() != *at) {
            wrong.push(format!(
                "{body}
   NetLogo: {want:?} at {at:?}
   native:  {words:?} at {pointed:?}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} differ:
{}",
        wrong.len(),
        CASES.len(),
        wrong.join(
            "
"
        )
    );
}
