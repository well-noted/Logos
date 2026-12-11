//! Which error `towardsxy` gives when more than one thing is wrong, compared against `heading`
//! (`heading_against_towards` in `closure.rs`) and on its own, as NetLogo 7.0.4 gives it (the
//! equality tool, `--dump-step 0`, 2026-11-26). The asking agent's position is
//! looked up before the point is worked out, by the tree and the compiled closures alike:
//! - a turtle or a patch always has a position, so a point that fails gives its own error,
//!   "Division by zero." in NetLogo too, x before y;
//! - for the observer (or a link) NetLogo names the context when it compiles the text, before
//!   any input runs; the engine names it when the call runs, also before the inputs, so the
//!   context error wins here as it does in NetLogo. NetLogo's words end "is turtle/patch-only.",
//!   and so do the engine's.
//!
//! Each runs 40 times, more than the 32 runs after which machine code is made for a body.

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ zero short ]
to setup
  set zero 0
  set short [1]
  crt 1 [ setxy 3 4 set heading 10 ]
end
to-report turtle-errors
  let out []
  ask turtle 0 [
    carefully [ set out lput (heading < towardsxy 0 (1 / zero)) out ] [ set out lput error-message out ]
    carefully [ set out lput (heading < towardsxy (1 / zero) (item 5 short)) out ] [ set out lput error-message out ]
    carefully [ set out lput (towardsxy 0 (1 / zero)) out ] [ set out lput error-message out ]
  ]
  ask patch 1 1 [ carefully [ set out lput (5 < towardsxy 0 (1 / zero)) out ] [ set out lput error-message out ] ]
  report out
end
to-report observer-against
  let r 0 carefully [ set r runresult "5 < towardsxy 0 (1 / zero)" ] [ set r error-message ] report r
end
to-report observer-alone
  let r2 0 carefully [ set r2 runresult "towardsxy 0 (1 / zero)" ] [ set r2 error-message ] report r2
end"#;

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.to_string(),
        other => format!("{other:?}"),
    }
}

#[test]
fn towardsxy_gives_netlogos_error_first() {
    let mut m = blank(CODE);
    m.run("setup").unwrap();
    let context = "You can't use TOWARDSXY in an observer context, because TOWARDSXY is turtle";
    for round in 0..40 {
        let Value::List(errors) = m.report("turtle-errors").unwrap() else {
            panic!("a list");
        };
        let errors: Vec<String> = errors.iter().map(text).collect();
        assert_eq!(errors, vec!["Division by zero."; 4], "round {round}");
        for reporter in ["observer-against", "observer-alone"] {
            let got = text(&m.report(reporter).unwrap());
            assert!(got.starts_with(context), "round {round}, {reporter}: {got}");
        }
    }
}
