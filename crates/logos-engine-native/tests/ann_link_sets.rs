//! A link's built-in variables set from constants and numbers (`set label ""`, `set color
//! [255 0 0 196]`, `set thickness 0.2 * abs weight`, the `recolor` of the Artificial Neural Net
//! models) leave what the general path leaves: the same values, and the same errors for a bad
//! color, a dead link or a thickness that isn't a number.

mod common;

use common::blank;

const CODE: &str = "links-own [ weight ]
to setup
  clear-all
  create-turtles 3
  ask turtle 0 [ create-links-to other turtles [ set weight random-float 2 - 1 ] ]
end
to fast
  ask links [
    set label \"\"
    set thickness 0.2 * abs weight
    ifelse weight > 0 [ set color [ 255 0 0 196 ] ] [ set color [ 0 0 255 196 ] ]
  ]
end
to general
  ask links [
    set label (word \"\")
    set thickness runresult \"0.2 * abs weight\"
    ifelse weight > 0 [ set color map [ c -> c ] [ 255 0 0 196 ] ] [ set color map [ c -> c ] [ 0 0 255 196 ] ]
  ]
end
to bad-range ask links [ set color [ 255 0 0 300 ] ] end
to bad-length ask links [ set color [ 255 0 ] ] end
to bad-item ask links [ set color [ 255 0 \"a\" ] ] end
to bad-thickness ask links [ set thickness \"a\" ] end
to-report state report [ (list label color thickness) ] of links end";

#[test]
fn built_in_link_variables_set_as_the_general_path_sets_them() {
    for seed in [1, 5, 99] {
        let mut a = blank(CODE);
        let mut b = blank(CODE);
        a.run(&format!("random-seed {seed} setup")).unwrap();
        b.run(&format!("random-seed {seed} setup")).unwrap();
        for round in 0..4 {
            a.run("fast").unwrap();
            b.run("general").unwrap();
            // Flip the sign of the weights between rounds so both colors are set, and the
            // second time round a color already held is set again.
            if round == 1 {
                a.run("ask links [ set weight 0 - weight ]").unwrap();
                b.run("ask links [ set weight 0 - weight ]").unwrap();
            }
            assert_eq!(
                format!("{:?}", a.report("state")),
                format!("{:?}", b.report("state")),
                "seed {seed} round {round}"
            );
        }
    }
}

#[test]
fn bad_colors_and_thickness_still_fail_the_same_way() {
    let mut a = blank(CODE);
    a.run("random-seed 1 setup").unwrap();
    let before = format!("{:?}", a.report("state"));
    for bad in ["bad-range", "bad-length", "bad-item", "bad-thickness"] {
        let err = a.run(bad).unwrap_err();
        let text = format!("{err:?}");
        match bad {
            "bad-thickness" => assert!(text.contains("THICKNESS"), "{text}"),
            "bad-range" => assert!(text.contains("0-255"), "{text}"),
            _ => assert!(text.contains("3 or 4 numbers"), "{text}"),
        }
        assert_eq!(
            before,
            format!("{:?}", a.report("state")),
            "{bad} changed a link"
        );
    }
}
