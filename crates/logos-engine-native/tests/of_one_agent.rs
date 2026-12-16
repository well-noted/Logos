//! `[ reporter ] of` one living turtle or link, for a reporter that works something out (the
//! form Intersecting Lines and Intersecting Links use for every pair, and ANN Multilayer's
//! `[ [ activation ] of end1 * weight ]`): the value is the one the same reporter gives when the
//! agent itself runs it under `ask`, bit for bit, through a procedure's input and after the
//! reporter has run often enough to become machine code. A dead turtle and `nobody` keep their
//! errors (the recorded texts are in `agent_kinds_refused.rs`, cases m27 and the `OF expected`
//! ones).

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ seen asked ]
turtles-own [ act ]
links-own [ weight ]
to setup
  clear-all
  crt 4 [ setxy random-xcor random-ycor set heading random-float 360 set size 10 + random 5 set act random-float 1 ]
  ask turtle 0 [ create-link-with turtle 1 [ set weight random-float 0.2 - 0.1 ] ]
  ask turtle 2 [ create-link-with turtle 3 [ set weight random-float 0.2 - 0.1 ] ]
end
to-report within? [ x ] report abs (xcor - x) <= abs (size / 2 * dx) end
to-report slope [ t ] report [ tan (90 - heading) ] of t end
to-report offset [ t m ] report [ ycor - xcor * m ] of t end
to-report inside [ t x ] report [ within? x ] of t end
to-report half [ l ] report [ link-length / 2 * sin link-heading ] of l end
to-report feed [ l ] report [ [ act ] of end1 * weight ] of l end
to round-of
  set seen (list)
  set asked (list)
  ask turtles [ rt 0.1 + who / 30 ]
  foreach sort turtles [ t ->
    let m slope t
    set seen lput m seen
    set seen lput offset t m seen
    set seen lput inside t 1.5 seen
    ask t [ set asked lput tan (90 - heading) asked ]
    ask t [ set asked lput (ycor - xcor * m) asked ]
    ask t [ set asked lput within? 1.5 asked ]
  ]
  foreach sort links [ l ->
    set seen lput half l seen
    set seen lput feed l seen
    ask l [ set asked lput (link-length / 2 * sin link-heading) asked ]
    ask l [ set asked lput ([ act ] of end1 * weight) asked ]
  ]
end
"#;

fn list(m: &mut logos_engine_native::Model, name: &str) -> Vec<Value> {
    match m.report(name) {
        Ok(Value::List(items)) => items.iter().cloned().collect(),
        other => panic!("{name} is {other:?}"),
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.to_bits() == y.to_bits(),
        (Value::Boolean(x), Value::Boolean(y)) => x == y,
        _ => false,
    }
}

#[test]
fn of_one_agent_is_the_agents_own_answer() {
    let mut m = blank(CODE);
    let ran = m.run("random-seed 42 setup");
    assert!(ran.is_ok(), "setup: {ran:?}");
    // Enough rounds for every reporter to have become machine code where it can.
    for round in 0..400 {
        let ran = m.run("round-of");
        assert!(ran.is_ok(), "round {round}: {ran:?}");
        let (seen, asked) = (list(&mut m, "seen"), list(&mut m, "asked"));
        assert_eq!(seen.len(), 16, "round {round}");
        assert_eq!(seen.len(), asked.len(), "round {round}");
        // Both lists hold three answers a turtle, then two a link, in the same order.
        for (i, (s, a)) in seen.iter().zip(&asked).enumerate() {
            assert!(
                same(s, a),
                "round {round}, item {i}: of gave {s:?}, ask gave {a:?}"
            );
        }
    }
}
