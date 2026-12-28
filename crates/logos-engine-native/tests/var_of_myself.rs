//! A variable compared with `[ v ] of myself` is read in place (`closure.rs`), and `in-radius`
//! keeps the few turtles it finds on the stack and the patches it looks at in one list
//! (`prims/agents.rs`). Each gives what the general path gives: the comparison with the other
//! side worked out by other code (`[ [ v ] of self ] of myself`), and the turtles within a
//! radius as `distance` finds them, as a sorted list of who numbers.

mod common;

use common::blank;

const CODE: &str = "globals [ g ]
turtles-own [ leader other-var ]
to setup
  clear-all
  resize-world -5 5 -5 5
  create-turtles 150 [
    setxy random-xcor random-ycor
    set leader self
    set other-var random 3
  ]
  ask turtles [
    let r random 6
    if r = 0 [ set leader one-of turtles ]
    if r = 1 [ set leader random 3 ]
    if r = 2 [ set leader \"a\" ]
    if r = 3 [ set leader nobody ]
  ]
  ask n-of 20 turtles [ die ]
end
to-report own-ne report [ count turtles with [ leader != [ leader ] of myself ] ] of turtles end
to-report gen-ne report [ count turtles with [ leader != [ [ leader ] of self ] of myself ] ] of turtles end
to-report own-eq report [ count turtles with [ leader = [ leader ] of myself ] ] of turtles end
to-report gen-eq report [ count turtles with [ leader = [ [ leader ] of self ] of myself ] ] of turtles end
to-report own-mixed report [ count turtles with [ other-var != [ leader ] of myself ] ] of turtles end
to-report gen-mixed report [ count turtles with [ other-var != [ [ leader ] of self ] of myself ] ] of turtles end
to-report own-num report [ count turtles with [ other-var = [ other-var ] of myself ] ] of turtles end
to-report gen-num report [ count turtles with [ other-var = [ [ other-var ] of self ] of myself ] ] of turtles end
to-report own-radius-1 report [ sort [ who ] of turtles in-radius 1 ] of turtles end
to-report gen-radius-1 report [ sort [ who ] of turtles with [ distance myself <= 1 ] ] of turtles end
to-report own-radius-3 report [ sort [ who ] of turtles in-radius 3 ] of turtles end
to-report gen-radius-3 report [ sort [ who ] of turtles with [ distance myself <= 3 ] ] of turtles end
to-report own-radius-big report [ sort [ who ] of turtles in-radius 20 ] of turtles end
to-report gen-radius-big report [ sort [ who ] of turtles with [ distance myself <= 20 ] ] of turtles end";

#[test]
fn values_read_in_place_and_stacked_radius_give_what_the_general_path_gives() {
    let mut wrong = Vec::new();
    for seed in [1, 7, 42] {
        for name in [
            "ne",
            "eq",
            "mixed",
            "num",
            "radius-1",
            "radius-3",
            "radius-big",
        ] {
            let mut a = blank(CODE);
            a.run(&format!("random-seed {seed} setup")).unwrap();
            let mut b = blank(CODE);
            b.run(&format!("random-seed {seed} setup")).unwrap();
            let own = format!("{:?}", a.report(&format!("own-{name}")));
            let general = format!("{:?}", b.report(&format!("gen-{name}")));
            if own != general {
                wrong.push(format!("seed {seed} {name}: {own} against {general}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
