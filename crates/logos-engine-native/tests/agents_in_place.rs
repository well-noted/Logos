//! A variable compared with `myself` or `self` is read in place, and `min-one-of` and
//! `max-one-of` list their members into a list the machine keeps (`closure.rs`). Each gives
//! what the general path gives: the same comparison with the agent worked out by other code
//! (`[ self ] of myself`), and the same `min-one-of` written so it lists its members anew
//! (`with [ true ]` of the set).

mod common;

use common::blank;

const CODE: &str = "globals [ g ]
breed [ shops shop ]
breed [ carts cart ]
turtles-own [ t price ]
patches-own [ owner ]
links-own [ l ]
to setup
  clear-all
  create-shops 6 [ setxy random-xcor random-ycor set price random 10 ]
  create-carts 30 [ setxy random-xcor random-ycor set price random 10 ]
  ask turtle 0 [ create-links-with other shops ]
  ask patches [
    let r random 8
    set owner (ifelse-value
      r = 0 [ one-of shops ] r = 1 [ nobody ] r = 2 [ one-of carts ] r = 3 [ self ]
      r = 4 [ one-of links ] r = 5 [ 3 ] r = 6 [ \"a shop\" ] [ one-of turtles ])
  ]
  ask turtle 3 [ die ]
  ask n-of 5 carts [ die ]
end
to-report own-myself report [ count patches with [ owner = myself ] ] of turtles end
to-report gen-myself report [ count patches with [ owner = [ self ] of myself ] ] of turtles end
to-report own-not report [ count patches with [ owner != myself ] ] of turtles end
to-report gen-not report [ count patches with [ owner != [ self ] of myself ] ] of turtles end
to-report own-self report count patches with [ owner = self ] end
to-report gen-self report count patches with [ owner = [ self ] of self ] end
to-report own-left report [ count patches with [ myself = owner ] ] of turtles end
to-report gen-left report [ count patches with [ [ self ] of myself = owner ] ] of turtles end
to-report own-min report [ min-one-of shops [ price + distance myself ] ] of patches end
to-report gen-min report [ min-one-of (shops with [ true ]) [ price + distance myself ] ] of patches end
to-report own-max report [ max-one-of turtles [ price - distance myself ] ] of n-of 50 patches end
to-report gen-max report [ max-one-of (turtles with [ true ]) [ price - distance myself ] ] of n-of 50 patches end
to-report own-nest report [ min-one-of carts [ [ price ] of min-one-of shops [ distance myself ] ] ] of shops end
to-report gen-nest report [ min-one-of (carts with [ true ]) [ [ price ] of min-one-of (shops with [ true ]) [ distance myself ] ] ] of shops end";

#[test]
fn agents_read_in_place_give_what_the_general_path_gives() {
    let mut wrong = Vec::new();
    for seed in [1, 7, 42] {
        for name in ["myself", "not", "self", "left", "min", "max", "nest"] {
            // The same draws on both: each pair from the same world and the same seed.
            let mut a = blank(CODE);
            a.run(&format!("random-seed {seed} setup")).unwrap();
            let mut b = blank(CODE);
            b.run(&format!("random-seed {seed} setup")).unwrap();
            for round in 0..3 {
                let own = format!("{:?}", a.report(&format!("own-{name}")));
                let general = format!("{:?}", b.report(&format!("gen-{name}")));
                if own != general {
                    wrong.push(format!(
                        "{name}, seed {seed}, round {round}: {own} where the general path gives {general}"
                    ));
                }
                let (x, y) = (a.report("random 1000000"), b.report("random 1000000"));
                if format!("{x:?}") != format!("{y:?}") {
                    wrong.push(format!("{name}, seed {seed}, round {round}: draws differ"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
