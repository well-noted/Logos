//! `layout-spring` pulls linked turtles together by the straight distance between them, not the
//! shorter way round a world that wraps, as NetLogo 7.0.4 does (`src/prims/links.rs`).
//!
//! Team Assembly (a 101 by 101 world that wraps) parted from NetLogo at step 143 of seed 4: a
//! link 56.5 long in y, which the wrapped distance made 44.9, moved its two ends about 1e-5
//! from NetLogo's places. Here two of the three links reach more than half the world across,
//! in the 33 by 33 wrapping world of the blank model. `WANT` is NetLogo 7.0.4's report after
//! setup and after each of 5 `layout-spring` calls (headless, BehaviorSpace, measured without
//! any access to its internals, 2026-11-16).

mod common;

use common::{blank, with_big_stack};
use logos_engine_native::Value;

const CODE: &str = "to setup
  clear-all
  random-seed 7
  create-turtles 4
  ask turtle 0 [ setxy 1 12 ]
  ask turtle 1 [ setxy 3 -13 ]
  ask turtle 2 [ setxy -15 2 ]
  ask turtle 3 [ setxy 14 2.5 ]
  ask turtle 0 [ create-link-with turtle 1 ]
  ask turtle 2 [ create-link-with turtle 3 ]
  ask turtle 1 [ create-link-with turtle 2 ]
end
to-report positions
  report map [ t -> (list [ who ] of t [ xcor ] of t [ ycor ] of t) ] sort turtles
end";

const WANT: [&str; 6] = [
    "[[0 1 12] [1 3 -13] [2 -15 2] [3 14 2.5]]",
    "[[0 1.237971294181917 10.68] [1 1.68 -11.68] [2 -13.68 0.7100477320805947] [3 12.68 2.4391120132939643]]",
    "[[0 1.2881281154655178 9.36] [1 0.3599999999999999 -10.36] [2 -12.36 -0.19757080755872325] [3 11.36 2.230220700142842]]",
    "[[0 1.1728341341227455 8.04] [1 -0.672989081301536 -9.04] [2 -11.04 -0.8207982519944566] [3 10.04 1.9367534187189446]]",
    "[[0 0.9460691965057557 6.719999999999999] [1 -1.3839251488117763 -7.719999999999999] [2 -9.719999999999999 -1.2293801859430502] [3 8.719999999999999 1.6027945374718804]]",
    "[[0 0.659309869468377 5.399999999999999] [1 -1.8535186635563392 -6.399999999999999] [2 -8.399999999999999 -1.4730523368960142] [3 7.399999999999999 1.2587179114349014]]",
];

#[test]
fn springs_pull_by_the_straight_distance_in_a_wrapping_world() {
    with_big_stack(|| {
        let mut m = blank(CODE);
        m.run("setup").unwrap();
        for (step, want) in WANT.iter().enumerate() {
            if step > 0 {
                m.run("layout-spring turtles links 0.18 0.01 1.2").unwrap();
            }
            match m.report("(word positions)") {
                Ok(Value::String(got)) => assert_eq!(&*got, *want, "after {step} calls"),
                other => panic!("{other:?}"),
            }
        }
    });
}
