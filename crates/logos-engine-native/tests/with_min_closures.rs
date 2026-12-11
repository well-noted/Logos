//! `with-max` and `with-min` (and `precision` in their keys) are compiled to closures
//! (`closure.rs`). Each gives what the general path gives: the members whose key is the best,
//! in the set's order, as found by `with` against the best key read separately.

mod common;

use common::blank;

const CODE: &str = "breed [ shops shop ]
turtles-own [ price ]
to setup
  clear-all
  create-shops 40 [ setxy random-xcor random-ycor set price random 6 ]
  create-turtles 10 [ setxy random-xcor random-ycor set price random 6 ]
end
to-report own-min report sort [ who ] of shops with-min [ price ] end
to-report gen-min report sort [ who ] of shops with [ price = min [ price ] of shops ] end
to-report own-max report [ sort [ who ] of shops with-max [ precision (price / 3) 1 ] ] of turtles end
to-report gen-max report [ sort [ who ] of shops with [ precision (price / 3) 1 = max [ precision (price / 3) 1 ] of shops ] ] of turtles end
to-report own-empty report sort [ who ] of shops with [ false ] with-min [ price ] end
to-report own-bad report sort [ who ] of shops with-min [ ifelse-value price > 2 [ \"a\" ] [ 1 ] ] end
to-report gen-bad report sort [ who ] of shops with [ price <= 2 ] end
to-report own-places report sort [ precision (price / 7) (price - 3) ] of shops end
to-report gen-places report sort [ precision (price / 7) ((price * 1) - 3) ] of shops end";

#[test]
fn with_min_and_with_max_give_what_the_general_path_gives() {
    for seed in [1, 7, 42] {
        let mut a = blank(CODE);
        a.run(&format!("random-seed {seed} setup")).unwrap();
        for name in ["min", "max", "places"] {
            let own = format!("{:?}", a.report(&format!("own-{name}")));
            let general = format!("{:?}", a.report(&format!("gen-{name}")));
            assert_eq!(own, general, "{name} seed {seed}");
        }
        assert_eq!(
            format!("{:?}", a.report("own-empty")),
            format!("{:?}", a.report("[ who ] of no-turtles"))
        );
        // A key that is not a number takes no part, as NetLogo 7.0.4 has it (probed).
        assert_eq!(
            format!("{:?}", a.report("own-bad")),
            format!("{:?}", a.report("gen-bad")),
            "bad seed {seed}"
        );
    }
}
