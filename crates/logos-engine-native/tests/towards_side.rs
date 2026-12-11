//! `heading < towardsxy x y` (and `>`, `<=`, `>=`) is decided from an approximate heading where
//! the turtle's heading is clearly on one side of the exact one (`heading_side` in
//! `prims/turtles.rs`, used by `heading_against_towards` in `closure.rs`). It must give what
//! the general path gives, the same answer or the same error: the same comparison with the
//! heading `towardsxy` gives held in a local, which the shortcut doesn't take. Turtles at
//! random places and at places on a half-patch lattice, headings random, whole numbers, on the
//! exact heading and a few steps of the number format either side of it, targets at patch
//! corners (as Rugby's `next-patch`) and anywhere, in worlds that wrap and that don't.

mod common;

use logos_engine_native::{Interface, Model, Topology, Value};

const CODE: &str = "globals [ bad checked errors ]
to place [ n ]
  crt n [ setxy random-xcor random-ycor set heading random-float 360 ]
  crt n [ setxy (floor (random-xcor * 2)) / 2 (floor (random-ycor * 2)) / 2 set heading random 360 ]
end
to compare-all [ tx ty ]
  let q 0
  let err \"\"
  carefully [ set q towardsxy tx ty ] [ set err error-message ]
  let r1 \"\" let r2 \"\" let r3 \"\" let r4 \"\"
  carefully [ set r1 heading < towardsxy tx ty ] [ set r1 error-message ]
  carefully [ set r2 heading > towardsxy tx ty ] [ set r2 error-message ]
  carefully [ set r3 heading <= towardsxy tx ty ] [ set r3 error-message ]
  carefully [ set r4 heading >= towardsxy tx ty ] [ set r4 error-message ]
  set checked checked + 4
  ifelse err != \"\"
  [ set errors errors + 1
    if r1 != err or r2 != err or r3 != err or r4 != err [ set bad bad + 1 ] ]
  [ if r1 != (heading < q) [ set bad bad + 1 ]
    if r2 != (heading > q) [ set bad bad + 1 ]
    if r3 != (heading <= q) [ set bad bad + 1 ]
    if r4 != (heading >= q) [ set bad bad + 1 ] ]
end
to try-all
  set bad 0 set checked 0 set errors 0
  ask turtles [
    ;; the corners of the patch the turtle is on, as `next-patch` asks
    compare-all (pxcor + 0.5) (pycor + 0.5)
    compare-all (pxcor + 0.5) (pycor - 0.5)
    compare-all (pxcor - 0.5) (pycor - 0.5)
    compare-all (pxcor - 0.5) (pycor + 0.5)
    compare-all random-xcor random-ycor
    compare-all xcor ycor
    compare-all xcor (ycor + 1e-9)
    compare-all (xcor + 1e-9) ycor
    compare-all (xcor - 1e-6) (ycor + 1)
    compare-all (xcor + 3) (ycor + 3)
    ;; on and next to the exact heading
    let tx random-xcor let ty random-ycor
    let h 0
    carefully [ set h towardsxy tx ty ] [ set h -1 ]
    if h >= 0 [
      let keep heading
      set heading h
      compare-all tx ty
      set heading h + 1e-9
      compare-all tx ty
      set heading h - 1e-9
      compare-all tx ty
      set heading h + 0.0015
      compare-all tx ty
      set heading h - 0.0015
      compare-all tx ty
      set heading h + 0.0025
      compare-all tx ty
      set heading h - 0.0025
      compare-all tx ty
      set heading keep
    ]
  ]
end";

fn text(v: Value) -> String {
    match v {
        Value::String(s) => s.to_string(),
        other => panic!("{other:?}"),
    }
}

fn number(v: Value) -> f64 {
    match v {
        Value::Number(n) => n,
        other => panic!("{other:?}"),
    }
}

#[test]
fn deciding_from_an_approximate_heading_gives_the_general_paths_answers() {
    for (world, n) in [
        (((-16, 16), (-16, 16), true, true), 300),
        (((0, 40), (0, 25), false, false), 300),
        (((-12, 12), (-10, 10), true, false), 200),
        (((-1, 1), (-1, 1), true, true), 30),
    ] {
        let (x, y, wrap_x, wrap_y) = world;
        let topology = Topology::new(x, y, wrap_x, wrap_y).unwrap();
        let interface = Interface {
            globals: Vec::new(),
            plots: Vec::new(),
        };
        let mut m = Model::new(common::language(), &[CODE], &interface, topology, 0).unwrap();
        m.run(&format!("random-seed 11 place {n}")).unwrap();
        for round in 0..4 {
            m.run("try-all").unwrap();
            assert_eq!(number(m.report("bad").unwrap()), 0.0, "{world:?} {round}");
            assert!(number(m.report("checked").unwrap()) > 100.0 * f64::from(n));
            m.run("ask turtles [ rt random 360 let d random-float 2 if can-move? d [ fd d ] ]")
                .unwrap();
        }
        // Targets on the turtle itself raise `towardsxy`'s own error, in the comparisons too.
        assert!(number(m.report("errors").unwrap()) > 0.0, "{world:?}");
    }
}

/// The error comes after the turtle's position and the inputs have been worked out, in order:
/// an input that fails fails first, and the heading's own comparison is never reached.
#[test]
fn the_inputs_are_worked_out_once_and_in_order() {
    let code = "globals [ trace ]
to-report x1 set trace lput 1 trace report 0.5 end
to-report y1 set trace lput 2 trace report 0.5 end
to-report boom set trace lput 3 trace let z 0 report 1 / z end
to-report t1 report heading < towardsxy x1 y1 end
to-report t2 report heading > towardsxy x1 boom end
to-report t3 report heading <= towardsxy boom y1 end
to-report logged report reduce word (fput \"\" trace) end";
    let topology = Topology::new((-5, 5), (-5, 5), true, true).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let mut m = Model::new(common::language(), &[code], &interface, topology, 0).unwrap();
    m.run("set trace [] crt 1 [ setxy 2 2 set heading 10 ]")
        .unwrap();
    m.run("ask turtle 0 [ let r t1 ]").unwrap();
    assert_eq!(text(m.report("logged").unwrap()), "12");
    m.run("set trace []").unwrap();
    assert!(m.run("ask turtle 0 [ let r t2 ]").is_err());
    assert_eq!(text(m.report("logged").unwrap()), "13");
    m.run("set trace []").unwrap();
    assert!(m.run("ask turtle 0 [ let r t3 ]").is_err());
    assert_eq!(text(m.report("logged").unwrap()), "3");
}
