//! `with-local-randomness` inside another: every block, at any depth, starts from a copy of the
//! model's generator as it stands (which no block advances), not from where the enclosing
//! block's draws have taken it; when an inner block ends, the enclosing block goes on from where
//! it was. The answers are NetLogo 7.0.4's, recorded by running each case in NetLogo (seed 7 before
//! each case), so no NetLogo is needed here.

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ r ]
breed [ labelers labeler ]
to rec [ name ]
  set r lput (list name color heading) r
end
to note [ name v ]
  set r lput (list name v) r
end
to make-label-proc
  with-local-randomness [ create-labelers 1 [ rec "inproc" ] ]
end
to-report local-draw
  let v 0
  with-local-randomness [ set v random-float 1 ]
  report v
end
"#;

/// (the case's commands, run after `clear-all set r [] random-seed 7`; `r` as NetLogo left it, shown
/// by `word`, which writes strings without their quotes).
const CASES: &[(&str, &str)] = &[
    (
        r#"with-local-randomness [ ask patches [ ] with-local-randomness [ crt 1 [ rec "nest-askp" ] ] ]"#,
        r#"[[nest-askp 95 146]]"#,
    ),
    (
        r#"with-local-randomness [ ask patches [ ] make-label-proc ]"#,
        r#"[[inproc 95 146]]"#,
    ),
    (
        r#"with-local-randomness [ note "o" random 100 with-local-randomness [ crt 1 [ rec "i" ] ] ]"#,
        r#"[[o 66] [i 95 146]]"#,
    ),
    (
        r#"with-local-randomness [ note "o" random-float 1 with-local-randomness [ note "i" random-float 1 ] note "o2" random-float 1 ]"#,
        r#"[[o 0.07630828361718467] [i 0.07630828361718467] [o2 0.7799187946166429]]"#,
    ),
    (
        r#"with-local-randomness [ random-seed 3 note "o" random-float 1 with-local-randomness [ note "i" random-float 1 ] note "o2" random-float 1 ]"#,
        r#"[[o 0.5507978956509363] [i 0.07630828361718467] [o2 0.7081478214256323]]"#,
    ),
    (
        r#"with-local-randomness [ note "o" random-float 1 with-local-randomness [ random-seed 3 note "i" random-float 1 ] note "o2" random-float 1 ]"#,
        r#"[[o 0.07630828361718467] [i 0.5507978956509363] [o2 0.7799187946166429]]"#,
    ),
    (
        r#"with-local-randomness [ note "1" random-float 1 with-local-randomness [ note "2" random-float 1 with-local-randomness [ note "3" random-float 1 ] note "2b" random-float 1 ] note "1b" random-float 1 ]"#,
        r#"[[1 0.07630828361718467] [2 0.07630828361718467] [3 0.07630828361718467] [2b 0.7799187946166429] [1b 0.7799187946166429]]"#,
    ),
    (
        r#"with-local-randomness [ note "o" random-float 1 ask patch 0 0 [ with-local-randomness [ note "i" random-float 1 ] ] note "o2" random-float 1 ]"#,
        r#"[[o 0.07630828361718467] [i 0.07630828361718467] [o2 0.7799187946166429]]"#,
    ),
    (
        r#"note "m" random-float 1 with-local-randomness [ note "o" random-float 1 with-local-randomness [ note "i" random-float 1 ] ]"#,
        r#"[[m 0.07630828361718467] [o 0.7799187946166429] [i 0.7799187946166429]]"#,
    ),
    (
        r#"with-local-randomness [ note "o" random-float 1 note "i" local-draw note "o2" random-float 1 ]"#,
        r#"[[o 0.07630828361718467] [i 0.07630828361718467] [o2 0.7799187946166429]]"#,
    ),
    (
        r#"with-local-randomness [ repeat 3 [ with-local-randomness [ note "i" random-float 1 ] ] ]"#,
        r#"[[i 0.07630828361718467] [i 0.07630828361718467] [i 0.07630828361718467]]"#,
    ),
    (
        r#"with-local-randomness [ repeat 2 [ note "o" random-float 1 with-local-randomness [ note "i" random-float 1 ] ] ]"#,
        r#"[[o 0.07630828361718467] [i 0.07630828361718467] [o 0.7799187946166429] [i 0.07630828361718467]]"#,
    ),
    (
        r#"note "m" random-float 1 with-local-randomness [ note "1" random-float 1 with-local-randomness [ note "2" random-float 1 with-local-randomness [ note "3" random-float 1 ] ] ]"#,
        r#"[[m 0.07630828361718467] [1 0.7799187946166429] [2 0.7799187946166429] [3 0.7799187946166429]]"#,
    ),
    (
        r#"with-local-randomness [ with-local-randomness [ note "a" random-float 1 note "b" random-float 1 ] note "c" random-float 1 ]"#,
        r#"[[a 0.07630828361718467] [b 0.7799187946166429] [c 0.07630828361718467]]"#,
    ),
    (
        r#"with-local-randomness [ foreach [ 1 2 ] [ x -> note x random-float 1 with-local-randomness [ note "i" random-float 1 ] ] ]"#,
        r#"[[1 0.07630828361718467] [i 0.07630828361718467] [2 0.7799187946166429] [i 0.07630828361718467]]"#,
    ),
];

#[test]
fn nested_blocks_start_from_the_models_generator() {
    let mut failures = Vec::new();
    for (body, want) in CASES {
        let mut m = blank(CODE);
        let ran = m.run(&format!("clear-all set r [] random-seed 7 {body}"));
        assert!(ran.is_ok(), "{body}: {ran:?}");
        let got = match m.report("(word r)") {
            Ok(Value::String(s)) => s.to_string(),
            other => panic!("r is {other:?}"),
        };
        // The model's own generator is as it was: with no draw outside the blocks, the next
        // draw is the first after `random-seed 7`, as in NetLogo.
        let after = m.report("random 1000000");
        let main_drew = body.starts_with("note");
        if got != *want || (!main_drew && after != Ok(Value::Number(818466.0))) {
            failures.push(format!(
                "{body}\n   NetLogo: {want}\n   native:  {got} then {after:?}"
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
