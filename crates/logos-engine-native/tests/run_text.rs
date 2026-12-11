//! `run` and `runresult` with text against NetLogo 7.0.4's own values: the code below ran as a
//! model's setup in NetLogo through the bridge (the equality tool, `--dump-step 0`), and
//! `tests/data/run_text_netlogo.txt` is its `out` from the exported world, one item per case.
//! The cases: the same text from two sites whose locals have different names, text reading two
//! of its inputs, text that sets one of its inputs (a copy), text that fails to compile and
//! text that fails as it runs (the same error at each call), `stop` in `run` text, Urban Suite -
//! Cells' `turn-on?` (text built with `word` for each patch), text in an anonymous reporter
//! and without locals, and `word` of numbers. The cases run from procedures whose locals are
//! in the machine's slots and from ones that keep them in a frame (they make an anonymous
//! reporter). Setup runs 40 times, more than the 32 runs after which machine code is made for
//! a body, so compiled code and machine code are checked too, in each way the suite runs.
//!
//! The items in `KNOWN` differ from NetLogo in the engine; each is held to the engine's value, so a change in
//! how text runs can't move them either. `run` and `runresult`'s errors for an input of the
//! wrong type, and for text given with more inputs, have NetLogo's words.

mod common;

use logos_engine_native::{Interface, Model, Topology, Value};

const CODE: &str = r#"globals [ out g ]
patches-own [ on? ]

to note [ x ] set out lput x out end

;; The same text from two sites with different local names.
to-report site-a [ x ] report runresult "x + 1" end
to-report site-b [ y ] let x y * 10 report runresult "x + 1" end
;; As site-a, but the anonymous reporter keeps the procedure's locals in a frame.
to-report site-a-framed [ x ] let f [ -> 0 ] report (runresult "x + 1") + (runresult f) end
;; Text reading two of its inputs.
to-report two-inputs [ x ] let y x * 3 report runresult "x - y" end
;; `run` setting one of its inputs sets its copy, not the caller's local.
to-report sets-copy [ x ] run "set x x + 100 note x" report x end
to-report sets-copy-framed [ x ] let f [ -> 0 ] run "set x x + 100 note x" report x + (runresult f) end
;; Text that fails to compile, and text that fails as it runs.
to bad-compile [ x ] carefully [ note runresult "x + nothing-by-this-name" ] [ note error-message ] end
to bad-run [ x ] carefully [ note runresult "x / 0" ] [ note error-message ] end
to bad-run-cmd [ x ] carefully [ run "set g item x [1 2]" note g ] [ note error-message ] end
to bad-type [ x ] carefully [ note runresult x ] [ note error-message ] end
;; `stop` in `run` text.
to stop-in-run [ x ] set g "none" run "if x > 0 [ stop ] set g \"not stopped\"" set g (word g " after " x) end
;; `stop` in `run` text inside an `ask`, and in a reporter procedure.
to stop-in-ask [ x ] set g "none" ask patch 0 0 [ run "if x > 0 [ stop ]" set g (word g " in ask") ] set g (word g " after ask") end
to-report stop-in-reporter [ x ] run "if x > 0 [ stop ]" report x end
to-report stop-in-runresult [ x ] report runresult "ifelse-value x > 0 [ 1 ] [ 2 ]" end
to bad-type-run [ x ] carefully [ run x ] [ note error-message ] end
;; Urban Suite - Cells' shape: a count given as text, then a comparison built with word.
to-report turn-on? [ hood test ]
  let cells runresult (word "count " hood " with [ on? ] ")
  report cells > 0 and runresult (word cells " " test)
end
;; In an anonymous reporter: text reading its input and the procedure's local.
to-report in-lambda [ x ] report map [ i -> runresult "i * x" ] [ 1 2 3 ] end
;; Text without locals to read.
to-report no-locals report runresult "count patches with [ on? ]" end

to setup
  clear-all
  set out []
  ask patches [ set on? (pxcor + 2 * pycor) mod 3 = 0 ]
  carefully [ note site-a 1 ] [ note error-message ]
  carefully [ note site-b 2 ] [ note error-message ]
  carefully [ note site-a-framed 3 ] [ note error-message ]
  carefully [ note site-a 4 ] [ note error-message ]
  carefully [ note site-b 5 ] [ note error-message ]
  carefully [ note two-inputs 5 ] [ note error-message ]
  carefully [ note sets-copy 6 ] [ note error-message ]
  carefully [ note sets-copy-framed 7 ] [ note error-message ]
  carefully [ bad-compile 1 ] [ note error-message ]
  carefully [ bad-compile 2 ] [ note error-message ]
  carefully [ bad-run 1 ] [ note error-message ]
  carefully [ bad-run 2 ] [ note error-message ]
  carefully [ bad-run-cmd 5 ] [ note error-message ]
  carefully [ bad-run-cmd 1 ] [ note error-message ]
  carefully [ bad-type 5 ] [ note error-message ]
  carefully [ bad-type [ 1 ] ] [ note error-message ]
  carefully [ stop-in-run 1 ] [ set g error-message ] note g
  carefully [ stop-in-run 0 ] [ set g error-message ] note g
  carefully [ stop-in-ask 1 ] [ set g error-message ] note g
  carefully [ stop-in-ask 0 ] [ set g error-message ] note g
  carefully [ note stop-in-reporter 1 ] [ note error-message ]
  carefully [ note stop-in-reporter 0 ] [ note error-message ]
  carefully [ note stop-in-runresult 1 ] [ note error-message ]
  carefully [ note (runresult "1" 2) ] [ note error-message ]
  carefully [ bad-type-run 5 ] [ note error-message ]
  carefully [ bad-type-run [ 1 ] ] [ note error-message ]
  carefully [ (run "note 1" 2) ] [ note error-message ]
  carefully [ note [ turn-on? "neighbors" "> 2" ] of patch 0 0 ] [ note error-message ]
  carefully [ note count patches with [ turn-on? "neighbors" "= 3" ] ] [ note error-message ]
  carefully [ note count patches with [ turn-on? "neighbors4" "< 2" ] ] [ note error-message ]
  carefully [ note count patches with [ turn-on? "neighbors" "!= 4" and turn-on? "neighbors4" ">= 1" ] ] [ note error-message ]
  carefully [ note in-lambda 4 ] [ note error-message ]
  carefully [ note no-locals ] [ note error-message ]
  carefully [ note (word 3 " " "> 2") ] [ note error-message ]
  carefully [ note (word 1.5 " " 1e20 " " -7 " " 9007199254740992 " " 0.1 " " 123456789012) ] [ note error-message ]
  carefully [ note (word true " " nobody " " [ 1 "a" ] " " patch 1 2) ] [ note error-message ]
  reset-ticks
end

to go
  tick
end
"#;

/// Items where the engine differs from NetLogo, with the engine's value, as the exported world
/// writes it.
const KNOWN: [(usize, &str); 4] = [
    // NetLogo: `+ expected input to be a number but got the anonymous reporter ...`: in a
    // procedure that makes an anonymous reporter, NetLogo's text reads another local for `x`.
    (2, "4"),
    // NetLogo: `none`: `stop` in `run` text also ends the procedure around it, and here the
    // `carefully` block that called that procedure.
    (18, "\"none after 1\""),
    // NetLogo: `none after ask`: `stop` in `run` text ends the agent's `ask` block.
    (20, "\"none in ask after ask\""),
    // NetLogo: `the STOP-IN-REPORTER procedure failed to report a result`.
    (22, "1"),
];

/// The items of a list as NetLogo writes it, at its top level.
fn items(text: &str) -> Vec<String> {
    let inner = &text[1..text.len() - 1];
    let (mut out, mut cur, mut depth, mut quoted, mut escaped) =
        (Vec::new(), String::new(), 0, false, false);
    for ch in inner.chars() {
        if quoted {
            cur.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
            continue;
        }
        match ch {
            '"' => quoted = true,
            '[' => depth += 1,
            ']' => depth -= 1,
            ' ' if depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `out`'s items as the exported world writes them: strings quoted, a quote in one as `\"`.
fn shown(m: &mut Model) -> Vec<String> {
    let Value::List(pairs) = m
        .report("map [ x -> list (is-string? x) (word x) ] out")
        .unwrap()
    else {
        panic!("out is a list");
    };
    pairs
        .iter()
        .map(|pair| match pair {
            Value::List(p) => match (p.iter().next(), p.iter().nth(1)) {
                (Some(Value::Boolean(true)), Some(Value::String(s))) => {
                    format!("\"{}\"", s.replace('"', "\\\""))
                }
                (Some(Value::Boolean(false)), Some(Value::String(s))) => s.to_string(),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn run_text_gives_netlogos_values() {
    let mut want = items(include_str!("data/run_text_netlogo.txt").trim());
    for (i, native) in KNOWN {
        assert_ne!(want[i], native, "item {i} is known to differ");
        want[i] = native.to_string();
    }
    let topology = Topology::new((0, 19), (0, 19), true, true).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let mut m = Model::new(common::language(), &[CODE], &interface, topology, 0).unwrap();
    for round in 0..40 {
        m.run("setup").unwrap();
        let got = shown(&mut m);
        let wrong: Vec<String> = (0..want.len().max(got.len()))
            .filter(|i| got.get(*i) != want.get(*i))
            .map(|i| {
                format!(
                    "item {i}: native {:?}, wanted {:?}",
                    got.get(i),
                    want.get(i)
                )
            })
            .collect();
        assert!(wrong.is_empty(), "round {round}:\n{}", wrong.join("\n"));
    }
}
