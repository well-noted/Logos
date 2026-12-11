//! `item` and `one-of` of a list written in the code are worked out without copying the list, and,
//! when the list holds only numbers and a number is wanted, without making a value
//! (`number_items` in `closure.rs`). They must give what the same code gives with the list held
//! in a global, which isn't taken that way: the same item, the same error, and the same draw
//! from the generator, in the same order.

mod common;

use logos_engine_native::{Interface, Model, Topology, Value};

const CODE: &str = "globals [ lst mixed ]
to init
  set lst [0 1 1 0 -1 -1]
  set mixed [1 \"a\" true [2 3] nobody]
end
to-report lit [ i ]
  let r 0 carefully [ set r (0 + item i [0 1 1 0 -1 -1]) ] [ set r error-message ] report r
end
to-report gen [ i ]
  let r2 0 carefully [ set r2 (0 + item i lst) ] [ set r2 error-message ] report r2
end
to-report lit-value [ i ]
  let r3 0 carefully [ set r3 item i [0 1 1 0 -1 -1] ] [ set r3 error-message ] report r3
end
to-report gen-value [ i ]
  let r4 0 carefully [ set r4 item i lst ] [ set r4 error-message ] report r4
end
to-report lit-mixed [ i ]
  let r5 0 carefully [ set r5 item i [1 \"a\" true [2 3] nobody] ] [ set r5 error-message ] report r5
end
to-report gen-mixed [ i ]
  let r6 0 carefully [ set r6 item i mixed ] [ set r6 error-message ] report r6
end
to-report indexes
  report [-2 -1.5 -1 -0.5 0 0.5 1 1.9 2 5 5.5 6 6.0000001 100 1e300 \"a\" true nobody]
end
to-report lits report map [ i -> lit i ] indexes end
to-report gens report map [ i -> gen i ] indexes end
to-report lit-values report map [ i -> lit-value i ] indexes end
to-report gen-values report map [ i -> gen-value i ] indexes end
to-report lit-mixeds report map [ i -> lit-mixed i ] indexes end
to-report gen-mixeds report map [ i -> gen-mixed i ] indexes end
;; an index worked out from a turtle's heading, as Hex Turtles does
to-report lit-heading
  report [ (0 + item (heading / 60) [0 1 1 0 -1 -1]) + (item (heading / 60) [1 0.5 -0.5 -1 -0.5 0.5]) ] of turtles
end
to-report gen-heading
  report [ (0 + item (heading / 60) lst) + (item (heading / 60) [1 0.5 -0.5 -1 -0.5 0.5]) ] of turtles
end
to-report draws-lit
  random-seed 5
  let a n-values 60 [ 0 + one-of [-60 0 0 0 0 0 60] ]
  let b n-values 60 [ one-of [-60 0 0 0 0 0 60] ]
  let c n-values 60 [ one-of [1 \"a\" true [2 3] nobody] ]
  report (list a b c random 1000000)
end
to-report draws-gen
  random-seed 5
  let l [-60 0 0 0 0 0 60]
  set mixed [1 \"a\" true [2 3] nobody]
  let a n-values 60 [ 0 + one-of l ]
  let b n-values 60 [ one-of l ]
  let c n-values 60 [ one-of mixed ]
  report (list a b c random 1000000)
end
to-report turn-lit
  ask turtles [ set heading 60 * (who mod 6) ]
  random-seed 9
  ask turtles [ rt one-of [-60 0 0 0 0 0 60] ]
  report [heading] of turtles
end
to-report turn-gen
  ask turtles [ set heading 60 * (who mod 6) ]
  random-seed 9
  let l [-60 0 0 0 0 0 60]
  ask turtles [ rt one-of l ]
  report [heading] of turtles
end
to-report empty-one
  let r7 0 carefully [ set r7 one-of [] ] [ set r7 error-message ] report r7
end";

// turn-lit and turn-gen turn the turtles, so each sets the same headings before it draws.
fn same(m: &mut Model, a: &str, b: &str) {
    // `of turtles` asks the turtles in a random order, so each side starts from the same seed:
    // a different order then means a different draw, not just a later one.
    m.run("random-seed 11").unwrap();
    let x = m.report(a).unwrap();
    m.run("random-seed 11").unwrap();
    let y = m.report(b).unwrap();
    assert_eq!(format!("{x:?}"), format!("{y:?}"), "{a} against {b}");
}

#[test]
fn a_list_written_in_the_code_gives_what_the_same_list_in_a_global_gives() {
    let topology = Topology::new((-8, 8), (-8, 8), true, true).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let mut m = Model::new(common::language(), &[CODE], &interface, topology, 0).unwrap();
    m.run("init crt 30 [ setxy random-xcor random-ycor set heading 60 * random 6 ]")
        .unwrap();
    for (a, b) in [
        ("lits", "gens"),
        ("lit-values", "gen-values"),
        ("lit-mixeds", "gen-mixeds"),
        ("lit-heading", "gen-heading"),
        ("draws-lit", "draws-gen"),
        ("turn-lit", "turn-gen"),
    ] {
        same(&mut m, a, b);
    }
    // The errors are there to be compared: some of the indexes are out of range.
    for (code, least) in [
        ("length filter [ v -> is-string? v ] lits", 5.0),
        ("length filter [ v -> is-number? v ] lits", 5.0),
    ] {
        match m.report(code).unwrap() {
            Value::Number(n) => assert!(n >= least, "{code}: {n}"),
            other => panic!("{other:?}"),
        }
    }
    assert!(matches!(m.report("empty-one").unwrap(), Value::String(_)));
}
