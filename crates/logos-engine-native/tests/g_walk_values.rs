//! `value = list a b ...` with up to four inputs compared without making the list, and a turtle
//! read by `[v] of myself` in a `with` condition kept for the walk (`closure.rs`). Answers must be
//! those of the tree on every engine the suite runs: the order inputs are worked out in (the
//! first side, then the inputs left to right, all of them even when the first item differs), what
//! is equal to a list, errors, and a leader that changes between walks.

mod common;

use common::blank;

const CODE: &str = r#"globals [ n ]
turtles-own [ leader k ]
to-report bump set n n + 1 report n end
to-report same [ x y ] report [1 2] = list x y end
to-report differ [ x y ] report [1 2] != list x y end
to-report bad-first [ x ] report [1 2] = list x bump end
to-report calls [ x ] set n 0 let r ([5 6] = list x bump) report (list r n) end
to-report not-a-list [ x ] report x = list 1 2 end
to-report nested [ x ] report [[1 2] 3] = list list 1 x 3 end
to-report five report [1 2 3 4 5] = (list 1 2 3 4 5) end
to-report wrong-len report [1 2 3] = (list 1 2) end
to-report err report [1 2] = list 1 (1 / (n * 0)) end
to-report tur-set
  clear-all
  create-turtles 6 [ set k who ]
  ask turtles [ set leader self ]
  ask turtle 1 [ set leader turtle 0 ]
  ask turtle 3 [ set leader turtle 2 ]
  ask turtle 5 [ set leader 7 ]
  report sort-by [ [a b] -> first a < first b ] [(list who count turtles with [leader != [leader] of myself])] of turtles
end
to-report tur-change
  let before 0
  ask turtle 0 [ set before count turtles with [leader = [leader] of myself] ]
  ask turtle 0 [ set leader turtle 4 ]
  let after 0
  ask turtle 0 [ set after count turtles with [leader = [leader] of myself] ]
  report (list before after)
end"#;

const ROUNDS: usize = 40;

fn text(m: &mut logos_engine_native::Model, reporter: &str) -> String {
    match m.report(reporter) {
        Ok(v) => format!("{v:?}"),
        Err(e) => format!("error: {e}"),
    }
}

#[test]
fn list_comparison_and_kept_turtles_match_the_tree() {
    let mut m = blank(CODE);
    let mut first: Vec<String> = Vec::new();
    for round in 0..ROUNDS {
        let cases = [
            "same 1 2",
            "same 1 3",
            "same 2 2",
            "differ 1 2",
            "differ 0 2",
            "bad-first 1",
            "calls 5",
            "calls 4",
            "not-a-list 3",
            "not-a-list [1 2]",
            "nested 2",
            "nested 5",
            "five",
            "wrong-len",
            "err",
            "tur-set",
            "tur-change",
        ];
        let got: Vec<String> = cases.iter().map(|c| text(&mut m, c)).collect();
        if round == 0 {
            first = got;
        } else {
            assert_eq!(first, got, "round {round}");
        }
    }
    let expect = |i: usize| first[i].as_str();
    assert_eq!(expect(0), "Boolean(true)");
    assert_eq!(expect(1), "Boolean(false)");
    assert_eq!(expect(2), "Boolean(false)");
    assert_eq!(expect(3), "Boolean(false)");
    assert_eq!(expect(4), "Boolean(true)");
    assert_eq!(expect(8), "Boolean(false)");
    assert_eq!(expect(9), "Boolean(true)");
    assert_eq!(expect(12), "Boolean(true)");
    assert_eq!(expect(13), "Boolean(false)");
    assert_eq!(expect(6), "List([Boolean(false), Number(1.0)])");
    assert_eq!(expect(7), "List([Boolean(false), Number(1.0)])");
    let pairs: Vec<String> = [(0, 4), (1, 4), (2, 4), (3, 4), (4, 5), (5, 5)]
        .iter()
        .map(|(w, c)| format!("List([Number({w}.0), Number({c}.0)])"))
        .collect();
    assert_eq!(expect(15), format!("List([{}])", pairs.join(", ")));
    assert_eq!(expect(16), "List([Number(2.0), Number(2.0)])");
    assert!(expect(14).starts_with("error"), "{}", expect(14));
}
