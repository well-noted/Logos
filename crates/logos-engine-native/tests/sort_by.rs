//! `sort-by` calls its predicate in the order NetLogo 7.0.4 does (`src/prims/sortby.rs`).
//!
//! A predicate that draws random numbers, or counts its calls, shows it: the Dust Bowl model on
//! a real place sorts quarter sections by a distance that takes the mean over an agentset, which
//! draws, and its random stream parted from NetLogo's at the first call whose count differed.
//!
//! `tests/data/sort_by_recorded.json` is what NetLogo 7.0.4 recorded: for each of 95 lists (2 to
//! 500 items; random, with ties, and in ascending and descending runs) and a predicate (`<`, `>`
//! or `<=`), the pairs `(a, b)` the predicate was called with, in order, flattened. The test
//! replays them on the engine and compares the pairs, and checks the result is sorted and stable.

mod common;

use common::{blank, with_big_stack};
use logos_engine_native::Value;

const CODE: &str = "globals [ calls ]
to-report cmp-lt [ a b ] set calls lput (list a b) calls report a < b end
to-report cmp-gt [ a b ] set calls lput (list a b) calls report a > b end
to-report cmp-le [ a b ] set calls lput (list a b) calls report a <= b end";

fn numbers(value: &Value, out: &mut Vec<i64>) {
    match value {
        Value::Number(n) => out.push(*n as i64),
        Value::List(items) => items.iter().for_each(|v| numbers(v, out)),
        other => panic!("{other:?} is not a number or a list"),
    }
}

#[test]
fn the_predicate_is_called_as_netlogo_calls_it() {
    with_big_stack(|| {
        let file: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/data/sort_by_recorded.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert!(
            file["provenance"]
                .as_str()
                .unwrap()
                .contains("Recorded from NetLogo 7.0.4")
        );
        let fixture = file["cases"].as_array().unwrap();
        assert_eq!(fixture.len(), 95);
        let mut m = blank(CODE);
        let mut longest = 0;
        for case in fixture {
            let list: Vec<i64> = case["list"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect();
            let want: Vec<i64> = case["calls"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect();
            let predicate = case["predicate"].as_str().unwrap();
            let items: Vec<String> = list.iter().map(|n| n.to_string()).collect();
            m.run("set calls []").unwrap();
            m.run(&format!(
                "let sorted sort-by [ [ a b ] -> cmp-{predicate} a b ] [ {} ] set calls lput sorted calls",
                items.join(" ")
            ))
            .unwrap();
            // The last item of `calls` is the sorted list; the rest are the pairs.
            let all = m.report("calls").unwrap();
            let Value::List(parts) = all else {
                panic!("calls is not a list")
            };
            let mut got = Vec::new();
            let mut sorted = Vec::new();
            for (k, part) in parts.iter().enumerate() {
                if k + 1 == parts.len() {
                    numbers(part, &mut sorted);
                } else {
                    numbers(part, &mut got);
                }
            }
            assert_eq!(
                got.len(),
                want.len(),
                "{} items, {predicate}: the number of calls",
                list.len()
            );
            assert_eq!(got, want, "{} items, {predicate}: the calls", list.len());
            // The result: sorted, and a stable sort of the input for `<` and `>`.
            let mut expect = list.clone();
            match predicate {
                "lt" => expect.sort(),
                "gt" => expect.sort_by(|a, b| b.cmp(a)),
                _ => expect.sort(),
            }
            assert_eq!(
                sorted,
                expect,
                "{} items, {predicate}: the result",
                list.len()
            );
            longest = longest.max(list.len());
        }
        assert_eq!(longest, 500);
    });
}

#[test]
fn a_predicate_with_no_consistent_order_stops_where_netlogo_stops() {
    // A `<=` predicate on 32 items whose biggest value ends both runs: NetLogo's merge runs out
    // of items it was sure were there and raises an error (which `carefully` catches). The
    // engine must not panic. The calls up to the error and its message are recorded from NetLogo.
    with_big_stack(|| {
        let file: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/data/sort_by_recorded.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let mut m = blank(CODE);
        for case in file["errors"].as_array().unwrap() {
            let items: Vec<String> = case["list"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap().to_string())
                .collect();
            let predicate = case["predicate"].as_str().unwrap();
            m.run("set calls []").unwrap();
            m.run(&format!(
                "carefully [ let s sort-by [ [ a b ] -> cmp-{predicate} a b ] [ {} ] set calls lput s calls ] [ set calls lput error-message calls ]",
                items.join(" ")
            ))
            .unwrap();
            let Value::List(parts) = m.report("calls").unwrap() else {
                panic!("calls is not a list")
            };
            let parts: Vec<Value> = parts.iter().cloned().collect();
            let Some((Value::String(message), pairs)) =
                parts.split_last().map(|(l, r)| (l.clone(), r))
            else {
                panic!("no calls and no message")
            };
            let mut got = Vec::new();
            for part in pairs {
                numbers(part, &mut got);
            }
            let want: Vec<i64> = case["calls"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect();
            assert_eq!(got, want, "the calls before the error");
            assert_eq!(&*message, case["message"].as_str().unwrap());
        }
    });
}

#[test]
fn a_predicate_that_counts_its_calls_counts_what_netlogo_counted() {
    // Recorded from NetLogo 7.0.4 on this reporter, `a < b` with a counter: the number of calls
    // for each list, which an ordinary merge sort doesn't make.
    with_big_stack(|| {
        let mut m = blank("globals [ n ] to-report counting [ a b ] set n n + 1 report a < b end");
        for (list, calls) in [
            ("[ 3 1 2 ]", 6),
            ("[ 1 2 3 ]", 2),
            ("[ 3 2 1 ]", 4),
            ("[ 5 3 8 1 9 2 ]", 15),
            ("[ 1 2 3 4 5 6 7 8 9 10 ]", 9),
            ("[ 10 9 8 7 6 5 4 3 2 1 ]", 18),
            ("[ 4 4 4 4 4 ]", 8),
            ("[ 7 3 9 1 5 8 2 6 4 0 11 13 12 15 14 17 16 19 18 20 ]", 79),
        ] {
            m.run(&format!(
                "set n 0 let s sort-by [ [ a b ] -> counting a b ] {list}"
            ))
            .unwrap();
            let Value::Number(got) = m.report("n").unwrap() else {
                panic!("n")
            };
            assert_eq!(got as i64, calls, "{list}");
        }
    });
}
