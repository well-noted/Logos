//! `turtle-set`, `patch-set` and `link-set` of many agents, some given twice, and `modes` of
//! lists of numbers and other things: each agent or item once, in the order it first came.

mod common;

use common::blank;

const CODE: &str = r#"globals [ answers a b some ]
to setup
  clear-all
  set answers []
  create-turtles 60 [ setxy random-xcor random-ycor ]
  ask turtles with [ who mod 7 = 3 ] [ die ]
  ask n-of 25 turtles [ create-links-with n-of 2 other turtles ]
  set a n-of 21 turtles
  set b n-of 30 turtles
  set some []
end
to note [ x ] set answers lput (word x) answers end
; Each agent of a list of sets once, in order.
to-report once [ sets ]
  let found []
  foreach sets [ set-of -> foreach [ self ] of set-of [ x -> if not member? x found [ set found lput x found ] ] ]
  report found
end
to-report check [ got wanted ]
  report (list count got length wanted (count got = length wanted) (sort got = sort wanted))
end
to go
  note check (turtle-set a b a) (sentence [ self ] of a filter [ x -> not member? x a ] [ self ] of b)
  note check (turtle-set (list a turtle 0 turtle 0 nobody b)) remove-duplicates (sentence [ self ] of a turtle 0 [ self ] of b)
  note check (turtle-set turtle 1 turtle 1 (list turtle 2 turtle 1)) (list turtle 1 turtle 2)
  note check (patch-set patches patch 0 0 [ patch-here ] of turtles) sort patches
  note check (patch-set [ neighbors ] of a) remove-duplicates reduce sentence [ [ self ] of neighbors ] of a
  note check (link-set links [ my-links ] of turtles) sort links
  note [ who ] of (turtle-set b a)
  note one-of (turtle-set b a)
  carefully [ note (turtle-set a patch 0 0) ] [ note error-message ]
  carefully [ note (turtle-set a (list b 3)) ] [ note error-message ]
end
"#;

#[test]
fn each_agent_once() {
    for jit in [false, cfg!(feature = "jit")] {
        let mut m = blank(CODE);
        m.set_jit(jit).unwrap();
        m.run("random-seed 4 setup go").unwrap();
        let answers = format!("{:?}", m.report("answers").unwrap());
        assert_eq!(answers.matches("true true").count(), 6, "{answers}");
        assert_eq!(
            answers.matches("NOT a turtle").count()
                + answers.matches("TURTLE-SET expected").count(),
            2,
            "{answers}"
        );
    }
}

#[test]
fn modes_of_many() {
    let mut m = blank(CODE);
    let mut modes =
        |list: &str| format!("{:?}", m.report(&format!("(word modes {list})")).unwrap());
    for (list, wanted) in [
        ("[ 3 1 3 2 1 ]", "[3 1]"),
        ("[ 0.5 7 0.5 300 300 7 -1 ]", "[0.5 7 300]"),
        ("[ 0 -0.0 1 1 0 ]", "[0]"),
        ("(list -4 1e300 -4 255 256 1e300)", "[-4 1.0E300]"),
        ("(list \"a\" 1 \"a\" [ 1 ] 1 [ 1 ] true)", "[a 1 [1]]"),
        ("[]", "[]"),
        ("n-values 1000 [ i -> i mod 300 + 0.25 ]", ""),
    ] {
        let got = modes(list);
        if wanted.is_empty() {
            // 0.25 to 99.25, four times each.
            assert!(
                got.contains("[0.25 1.25 ") && got.contains(" 99.25]"),
                "{got}"
            );
        } else {
            assert!(got.contains(&format!("\"{wanted}\"")), "{list}: {got}");
        }
    }
}
