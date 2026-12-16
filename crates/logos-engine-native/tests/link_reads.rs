//! What link code reads with no closure in machine code (`[ v ] of end1`, `[ v ] of end2`,
//! `link-heading`, `link-length`) gives what its closure gives, bit for bit and error text
//! for error text: the same round is run 400 times in one process, waiting for the compiling
//! thread after each, so the first rounds run closures and the rest machine code once it is
//! made. The rounds take in undirected and directed links, a link whose end died, a link
//! that dies in the procedure reading it, one made in the middle of the round, a variable
//! that holds a list, and ends in the same position (no heading).

#![cfg(feature = "jit")]

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ seen kept ]
turtles-own [ act ]
links-own [ weight ]
directed-link-breed [ arrows arrow ]
undirected-link-breed [ bonds bond ]
to setup
  clear-all
  set seen []
  crt 7 [ setxy random-xcor random-ycor set act random-float 1 ]
  ask turtle 0 [ create-bond-with turtle 1 [ set weight 0.5 ] create-bond-with turtle 2 [ set weight 0.25 ] ]
  ask turtle 3 [ create-arrow-to turtle 4 [ set weight 2 ] create-arrow-from turtle 5 [ set weight 3 ] ]
  ask turtle 6 [ create-bond-with turtle 1 [ set weight -1 ] ]
  ask turtle 2 [ set act [ 1 2 ] ]
  ask turtle 5 [ setxy [ xcor ] of turtle 3 [ ycor ] of turtle 3 ]
  set kept bond 0 1
end
to-report span report ([ xcor ] of end1 + [ xcor ] of end2) / 2 end
to-report grow report [ act ] of end1 * weight + [ act ] of end2 end
to-report bearing report link-heading end
to-report half let h link-length / 2 report h end
to-report bent? report link-heading > 90 or [ ycor ] of end2 < 0 end
to-report far report [ ycor ] of end2 end
to-report doomed ask end1 [ die ] report [ xcor ] of end2 end
to note [ x ] set seen lput x seen end
to each-read
  foreach sort links [ l ->
    ask l [
      carefully [ note span ] [ note error-message ]
      carefully [ note grow ] [ note error-message ]
      carefully [ note bearing ] [ note error-message ]
      carefully [ note half ] [ note error-message ]
      carefully [ note bent? ] [ note error-message ]
      carefully [ note far ] [ note error-message ]
    ]
  ]
end
to grow-weights
  ask links with [ is-number? [ act ] of end1 and is-number? [ act ] of end2 ] [
    set weight weight + [ act ] of end1 * [ act ] of end2 - link-length / 100
  ]
end
to round-of
  each-read
  grow-weights grow-weights grow-weights
  foreach sort links [ l -> note [ weight ] of l ]
  ;; a link whose end died, read through a variable and by `of`
  ask turtle 1 [ die ]
  carefully [ note [ span ] of kept ] [ note error-message ]
  carefully [ ask kept [ note span ] ] [ note error-message ]
  ;; a link made in the middle of the round
  ask turtle 0 [ create-bond-with turtle 4 [ set weight 7 ] ]
  each-read
  ;; a link that dies in the procedure reading it
  carefully [ ask bond 0 2 [ note doomed ] ] [ note error-message ]
  each-read
end
"#;

fn shown(v: &Value) -> String {
    match v {
        Value::Number(x) => format!("number {:x}", x.to_bits()),
        other => format!("{other:?}"),
    }
}

fn round(m: &mut logos_engine_native::Model) -> Vec<String> {
    let ran = m.run("random-seed 7 setup round-of");
    assert!(ran.is_ok(), "{ran:?}");
    match m.report("seen") {
        Ok(Value::List(items)) => items.iter().map(shown).collect(),
        other => panic!("seen: {other:?}"),
    }
}

#[test]
fn link_reads_answer_the_same_in_machine_code() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut m = blank(CODE);
    m.set_jit(true).unwrap();
    let first = round(&mut m);
    // Every kind of answer is there: numbers, errors and a truth value.
    assert_eq!(first.len(), 74, "answers");
    assert!(first.iter().any(|s| s.contains("dead")), "{first:?}");
    assert!(
        first.iter().any(|s| s.contains("same position")),
        "{first:?}"
    );
    for n in 1..400 {
        jit_wait_idle();
        let again = round(&mut m);
        assert_eq!(again.len(), first.len(), "round {n}");
        let differ: Vec<String> = again
            .iter()
            .zip(&first)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| format!("{i}: {a} for {b}"))
            .collect();
        assert!(differ.is_empty(), "round {n}: {differ:#?}");
    }
    let made = m.jit_report().expect("machine code is on");
    assert!(made.functions >= 6, "{} functions made", made.functions);
}
