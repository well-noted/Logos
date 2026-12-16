//! `sum [ expr ] of s` adds what the members report without making the list: each answer
//! (the number's bits, or the error's text) and the random state after it are those of the
//! same `of` made into a list first and then summed. The values mix whole numbers, fractions
//! and numbers far apart in size, so a sum in any other order or from another start would
//! differ; the targets take in an empty agentset, one agent, links, patches, and values that
//! are not agentsets; the reporters strings passed over, an error, an infinite sum, and draws
//! of their own. With the `jit` feature each pair is asked 100 times, waiting for the
//! compiling thread after each, so it is compared in machine code too.

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ five ]
turtles-own [ act ]
links-own [ weight ]
to setup
  clear-all
  crt 6 [ setxy random-xcor random-ycor ]
  set five 5
  ask turtle 0 [ set act 1e16 ]
  ask turtle 1 [ set act 1 ]
  ask turtle 2 [ set act -1e16 ]
  ask turtle 3 [ set act 0.1 ]
  ask turtle 4 [ set act 3 ]
  ask turtle 5 [ set act [ 2 ] ]
  ask turtle 1 [ create-links-from other turtles with [ who < 5 ] [ set weight 0.5 + [ who ] of end1 ] ]
  ask turtle 3 [ create-link-to turtle 4 [ set weight 1e-3 ] ]
end
to-report insum report sum [ [ act ] of end1 * weight ] of my-in-links end
to-report insum-list let l [ [ act ] of end1 * weight ] of my-in-links report sum l end
to-report outsum report sum [ weight * [ act ] of end2 ] of my-out-links end
to-report outsum-list let l [ weight * [ act ] of end2 ] of my-out-links report sum l end
to-report doomed let w weight ask links with [ weight > 2 ] [ die ] report w * [ act ] of end2 end
to-report cull report sum [ doomed ] of my-out-links end
to-report cull-list let l [ doomed ] of my-out-links report sum l end
"#;

/// Each sum's reporter and target: asked as `sum [ e ] of s`, and with the list made first.
const SUMS: &[(&str, &str)] = &[
    ("act * 1", "turtles with [ who < 5 ]"),
    ("act * 1", "turtles with [ who > 99 ]"),
    ("act * 1", "turtles with [ who = 3 ]"),
    ("act + 0", "turtles"),
    (
        "ifelse-value who mod 2 = 0 [ act ] [ \"x\" ]",
        "turtles with [ who < 5 ]",
    ),
    ("1 / (who - 2)", "turtles"),
    ("act * 1e300", "turtles with [ who < 2 ]"),
    ("1e308 + 0", "turtles"),
    ("random 10 + act", "turtles with [ who < 5 ]"),
    ("weight * 2", "links"),
    ("[ act ] of end1 * weight", "links"),
    ("pxcor * 0.5 + pycor", "patches"),
    ("act * 1", "turtle 1"),
    ("act * 1", "nobody"),
    ("act * 1", "five"),
];

/// The model's code with, for sum `i`, `a{i}` adding the sum up as it comes and `b{i}` making
/// the list first.
fn code() -> String {
    let mut code = CODE.to_string();
    for (i, (e, s)) in SUMS.iter().enumerate() {
        code.push_str(&format!(
            "to-report a{i} report sum [ {e} ] of {s} end\n\
             to-report b{i} let l [ {e} ] of {s} report sum l end\n"
        ));
    }
    code
}

fn shown(r: Result<Value, impl std::fmt::Display>) -> String {
    match r {
        Ok(Value::Number(x)) => format!("number {:x}", x.to_bits()),
        Ok(v) => format!("value {v:?}"),
        Err(e) => format!("error {e}"),
    }
}

/// The answer, and the next draw as what the random state is after it.
fn asked(m: &mut logos_engine_native::Model, ask: &str) -> (String, String) {
    m.run("random-seed 7 setup").unwrap();
    let answer = shown(m.report(ask));
    let after = shown(m.report("random-float 1"));
    (answer, after)
}

#[test]
fn sum_of_adds_as_the_list_would() {
    let mut m = blank(&code());
    #[cfg(feature = "jit")]
    m.set_jit(true).unwrap();
    let mut asks: Vec<(String, String)> = (0..SUMS.len())
        .map(|i| (format!("a{i}"), format!("b{i}")))
        .collect();
    for (sum, listed) in [
        ("insum", "insum-list"),
        ("outsum", "outsum-list"),
        ("cull", "cull-list"),
    ] {
        for who in 0..6 {
            asks.push((
                format!("[ {sum} ] of turtle {who}"),
                format!("[ {listed} ] of turtle {who}"),
            ));
        }
    }
    let rounds = if cfg!(feature = "jit") { 100 } else { 1 };
    let mut differ = Vec::new();
    for (sum, listed) in &asks {
        let expected = asked(&mut m, listed);
        for round in 0..rounds {
            let got = asked(&mut m, sum);
            if got != expected {
                differ.push(format!("{sum}, ask {round}: {got:?} for {expected:?}"));
                break;
            }
            #[cfg(feature = "jit")]
            logos_engine_native::closure::jit_wait_idle();
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
}
