//! `with` whose condition begins with `distance myself <= r` (or `<`), `r` written in the
//! code, passes over the turtles out of reach without running the condition (`turtles_near`
//! in `closure.rs`). It must keep what the general path keeps: the same condition with `r`
//! given as a global, which the shortcut doesn't take. Turtles on a half-patch lattice put
//! many exactly at the radius and on patch edges; worlds that wrap both ways, in x only, in y
//! only and not at all, a 6 x 9 torus (the narrowest the shortcut takes with r = 1) and a 5 x 5
//! one where it stands aside. The nested `and` has pure later operands, so the shortcut takes it.

mod common;

use logos_engine_native::{Interface, Model, Topology, Value};

const CODE: &str = "globals [ r1 r2 kept ]
to place [ n ]
  crt n [ setxy (floor (random-xcor * 2)) / 2 (floor (random-ycor * 2)) / 2 ]
  crt n [ setxy random-xcor random-ycor ]
  crt 5 [ setxy max-pxcor + 0.4999999 random-ycor ]
  crt 5 [ setxy min-pxcor - 0.5 random-ycor ]
  crt 5 [ setxy random-xcor max-pycor + 0.4999999 ]
end
to-report mismatches
  set r1 1 set r2 2.5 set kept 0
  let bad 0
  ask turtles [
    let a turtles with [ distance myself <= 1 and who >= 0 ]
    let b turtles with [ distance myself <= r1 and who >= 0 ]
    if a != b [ set bad bad + 1 ]
    set kept kept + count a
    if (turtles with [ distance myself < 2.5 ]) != (turtles with [ distance myself < r2 ]) [ set bad bad + 1 ]
    if (other turtles with [ distance myself <= 0 ]) != (other turtles with [ distance myself <= r1 - 1 ]) [ set bad bad + 1 ]
    if (turtles with [ (distance myself <= 1.5 and xcor > 0) and who >= 10 ]) != (turtles with [ (distance myself <= r1 + 0.5 and xcor > 0) and who >= 10 ]) [ set bad bad + 1 ]
  ]
  ask patches [
    if (turtles with [ distance myself <= 1 ]) != (turtles with [ distance myself <= r1 ]) [ set bad bad + 1 ]
  ]
  report bad
end";

fn number(v: Value) -> f64 {
    match v {
        Value::Number(n) => n,
        other => panic!("{other:?}"),
    }
}

#[test]
fn passing_over_turtles_out_of_reach_keeps_what_the_general_path_keeps() {
    for (world, n) in [
        (((-12, 12), (-10, 10), true, true), 300),
        (((0, 30), (0, 20), false, false), 300),
        (((-12, 12), (-10, 10), true, false), 200),
        (((-12, 12), (-10, 10), false, true), 200),
        (((0, 5), (0, 8), true, true), 40),
        (((-2, 2), (-2, 2), true, true), 40),
    ] {
        let (x, y, wrap_x, wrap_y) = world;
        let topology = Topology::new(x, y, wrap_x, wrap_y).unwrap();
        let interface = Interface {
            globals: Vec::new(),
            plots: Vec::new(),
        };
        let mut m = Model::new(common::language(), &[CODE], &interface, topology, 0).unwrap();
        m.run(&format!("random-seed 7 place {n}")).unwrap();
        for _ in 0..3 {
            assert_eq!(number(m.report("mismatches").unwrap()), 0.0, "{world:?}");
            assert!(
                number(m.report("kept").unwrap()) > f64::from(n),
                "{world:?}"
            );
            m.run("ask turtles [ rt random 360 let d random-float 2 if can-move? d [ fd d ] ]")
                .unwrap();
        }
    }
}

/// A later input of the condition that runs commands: the shortcut stands aside (a procedure
/// call has effects), and the answers are NetLogo 7.0.4's (`tests/speed_paths_netlogo.rs`,
/// items 27 and 28). `step` moves the asking turtle onto a turtle five patches away before that
/// one is tested; `mover` brings a far turtle into reach.
#[test]
fn a_condition_that_moves_turtles_takes_no_shortcut() {
    let code = "to-report step fd 5 report true end
to-report mover ask turtle 3 [ setxy 0 0 ] report true end
to-report case-step
  clear-turtles
  crt 2 [ set heading 90 ]
  ask turtle 0 [ setxy 0 0 ]
  ask turtle 1 [ setxy 5 0 ]
  let n 0
  ask turtle 0 [ let a turtles with [ distance myself <= 1 and step ] set n count a ]
  report n
end
to-report case-mover
  clear-turtles
  crt 4
  ask turtles [ setxy 0 who * 3 ]
  ask turtle 3 [ setxy 8 8 ]
  let n 0
  ask turtle 0 [ let a turtles with [ distance myself <= 1 and mover ] set n count a ]
  report n
end";
    let topology = Topology::new((-10, 10), (-10, 10), true, true).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let mut m = Model::new(common::language(), &[code], &interface, topology, 0).unwrap();
    for _ in 0..6 {
        assert_eq!(number(m.report("case-step").unwrap()), 2.0);
        assert_eq!(number(m.report("case-mover").unwrap()), 2.0);
    }
}
