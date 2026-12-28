//! The list engine's cheaper paths give the same lists, the same equality and the same errors
//! as before, on every engine the suite runs (closures, the JIT at once and after warming up,
//! no JIT, the tree):
//!
//! - `lput` and `fput` put the item in place on a list nothing else holds, a vector (past 32
//!   items) as well as a short array; whatever else holds the list keeps the old one;
//! - `set G lput x G` (and `fput`) on a global changes the global's list in place: the item is
//!   worked out first and may change the global, and a global that isn't a list is left as it
//!   was before the same type error;
//! - `remove-duplicates` keeps the first of each group `=` calls equal, in order, for numbers
//!   (0 and -0 alike), strings, booleans, nested lists, agents (a dead turtle is `nobody`),
//!   agentsets and anonymous procedures;
//! - `but-first`, `but-last` and `sublist` of a long list share its items, and the part reads
//!   and changes as the same items made whole would;
//! - `item`, `list` and `n-values` of a constant read their inputs where they are and give the
//!   same items and errors, in the same order.

mod common;

use common::blank;

const CODE: &str = r#"globals [ g h n msg ]
turtles-own [ tl ]
to-report bump set n n + 1 report n end
to-report bump-g set g lput 99 g report bump end
to-report upto [ k ] report n-values k [ i -> i ] end
to-report from-to [ a b ] report n-values (b - a) [ i -> i + a ] end
to-report grown [ k ] let a [] repeat k [ set a lput bump a ] report a end

to-report tree-alias-local let a upto 40 let b a set a lput "x" a set a fput [1] a report (list length a length b last a first a last b) end
to-report tree-alias-outer let outer (list upto 40) let a item 0 outer set a lput 1 a report (list length a length item 0 outer) end
to-report tree-generic let a upto 40 let b lput 5 a let c fput 6 a report (list length a length b length c last b first c last a first a) end
to-report tree-mixed let a (list 1 "a" true nobody [1 [2]]) repeat 40 [ set a lput (list bump "s" [0]) a ] let b a set a fput -0 a report (list length a length b first a item 6 a last b) end
to-report merge-loop let m upto 50 let keep m repeat 30 [ set m lput (last m + 1) but-last m ] report (list m keep) end
to-report front-loop let m upto 50 let keep m repeat 30 [ set m fput (first m - 1) but-first m ] report (list m keep) end

to-report g-grow set g [] repeat 100 [ set g lput bump g ] report g end
to-report g-front set g [] repeat 40 [ set g fput bump g ] report g end
to-report g-alias set g upto 40 let a g set h g let outer (list g) set g lput 1 g set g fput 2 g report (list length a length h length item 0 outer length g first g last g) end
to-report g-short-alias set g [1 2] let a g set g lput 3 g report (list a g) end
to-report g-order set g [1 2] set g lput bump-g g report g end
to-report g-bad set g 5 set g lput bump g report g end
to-report g-bad-front set g "abc" set g fput bump g report g end
to-report h-bad set h 5 let x lput bump h report x end
to-report g-caught set g 5 set msg "" carefully [ set g lput 1 g ] [ set msg error-message ] report (list g msg) end
to-report g-nested set g (list [1 2] "a") repeat 40 [ set g lput (list g length g) g ] report (list length g item 0 g item 1 g last last g) end

to-report rd-ref [ xs ] let out [] foreach xs [ x -> if not member? x out [ set out lput x out ] ] report out end
to-report rd-same [ xs ] let a remove-duplicates xs let b rd-ref xs report length a = length b and a = b end
to-report rd-mixed report remove-duplicates (list 0 (0 * -1) 1 1.0 "1" "a" "a" true false true [1 2] [1 2] [0] (list (0 * -1)) [[1] "x"] [[1] "x"] [] [] nobody "" "") end
to-report rd-agents
  clear-all
  create-turtles 5
  ask turtle 0 [ create-link-with turtle 1 ]
  let t0 turtle 0 let t3 turtle 3 let t4 turtle 4
  ask t4 [ die ] ask t3 [ die ]
  let f [ -> 1 ]
  let xs (list t0 t4 nobody t3 t0 patch 0 0 patch 0 0 patch 1 0 link 0 1 link 0 1 turtles turtles (turtle-set t0) (turtle-set t0) f f [ -> 1 ] (list t0 nobody) (list t0 t3))
  let a remove-duplicates xs
  report (list length a (a = rd-ref xs) (item 1 a = nobody) (is-anonymous-reporter? item 7 a))
end
to-report rd-big
  let xs n-values 600 [ i -> (i * 7) mod 97 ]
  let ys map [ x -> list x (x mod 3) ] xs
  let zs n-values 300 [ i -> ifelse-value (i mod 2 = 0) [ i mod 13 ] [ word (i mod 13) "" ] ]
  let ws n-values 300 [ i -> ifelse-value (i mod 3 = 0) [ (i mod 5) * -1 ] [ i mod 5 ] ]
  report (list rd-same xs rd-same ys rd-same zs rd-same ws rd-same sentence xs zs length remove-duplicates xs length remove-duplicates ws)
end

to-report part-flat
  let a upto 550 let b but-last a let c but-first a let d sublist a 100 500 let e2 sublist d 10 300 let f but-first but-first e2
  report (list (b = upto 549) (c = from-to 1 550) (d = from-to 100 500) (e2 = from-to 110 400) (f = from-to 112 400) (a = upto 550))
end
to-report part-walk let a upto 550 let s 0 while [ not empty? a ] [ set s s + first a set a but-first a ] let b upto 550 let t 0 while [ not empty? b ] [ set t t + last b set b but-last b ] report (list s t) end
to-report part-change
  let a upto 100 let b but-last a set b lput "x" b set b fput "y" b
  let c replace-item 5 (but-first a) "z"
  let d sublist a 10 90
  report (list (a = upto 100) length b first b last b item 1 b item 5 c item 6 c (length c)
    (remove-item 0 d = from-to 11 90) (insert-item 1 d "q" = sentence (list 10 "q") from-to 11 90)
    (reverse d = reverse from-to 10 90) (sort d = d) (position 50 d) (member? 89 d) (member? 90 d)
    (sentence d d = sentence from-to 10 90 from-to 10 90) (map [ x -> x * 2 ] d = map [ x -> x * 2 ] from-to 10 90)
    (but-first d = from-to 11 90) (sublist d 0 0 = []) (sublist d 80 80 = []) (last d) (item 79 d))
end
to-report part-tree let a grown 100 let b but-last a let c but-first but-first a let d sublist a 20 80 report (list length b last b first c length d first d last d length a) end
to-report part-errors
  let a upto 40
  let out []
  carefully [ let x sublist a 5 41 ] [ set out lput error-message out ]
  carefully [ let x sublist a 10 5 ] [ set out lput error-message out ]
  carefully [ let x but-first upto 0 ] [ set out lput error-message out ]
  carefully [ let x but-last but-first upto 1 ] [ set out lput error-message out ]
  report out
end
to-report item-edges
  let a upto 40 let b [1 2 3] let i -0.5 let j 2.9 let k 0.99
  report (list item -0.5 a item 0.99 a item 39.9 a item i b item j b item k a item (-0.5) b item 1 (list "x" "y") item 0 "abc")
end
to-report ic-cmp
  let a [[3 "b"] [1 "a"] [3 "a"] [2 [1 2]]]
  let p item 0 a let q item 2 a let r item 3 a let i 1
  set h (list 5 "x" [1 2])
  report (list (item 0 p < item 0 q) (item 0 p = item 0 q) (item 1 p < item 1 q) (item 1 q != "a")
    (item i p > item i q) (item 1 r = [1 2]) (item 0 item 1 r = 2) (item 1 item 1 r) (item 2 h = item 1 r)
    (item 1 h < "y") (item 0 h + item 0 p) (item -0.5 p <= 3) (item 0 h = item 0 h) (max (list item 0 p item 0 r)))
end
to-report ic-str
  let s "Aab" let t "é" let i 1 let u "a"
  set h "AA"
  clear-turtles
  create-turtles 1 [ set tl "Aa" ]
  report (list (item 0 s = "A") (item 1 s = "A") (item i s = u) (item 2 s != "b") (item 0 h = item 1 h)
    (item 0 s = 65) (item 0 s = "Aa") (item 0 t = "é") (item 1 s = item 0 u) (item -0.5 s = "A") (item 1.9 s = "a")
    ([ (item 1 tl = "a") and (item 0 tl != "a") ] of turtle 0))
end
to-report ic-str-errors
  let s "Aab" let t "é"
  let out []
  carefully [ let x item 3 s = "A" ] [ set out lput error-message out ]
  carefully [ let x item -1 s = "A" ] [ set out lput error-message out ]
  carefully [ let x item 1 t = "A" ] [ set out lput error-message out ]
  report out
end
to-report ic-str-errors-plain
  let s "Aab" let t "é"
  let out []
  carefully [ let x item 3 s ] [ set out lput error-message out ]
  carefully [ let x item -1 s ] [ set out lput error-message out ]
  carefully [ let x item 1 t ] [ set out lput error-message out ]
  report out
end
to-report ic-order
  set n 0
  let a [1 2 3] let p [3 "b"]
  let out []
  carefully [ let x item 5 a < bump ] [ set out lput (list n error-message) out ]
  carefully [ let x bump < item 5 a ] [ set out lput (list n error-message) out ]
  carefully [ let x item 1 p < item 0 p ] [ set out lput (list n error-message) out ]
  carefully [ let x item 0 item 0 p = 1 ] [ set out lput (list n error-message) out ]
  report out
end
to-report ic-turtle
  clear-turtles
  create-turtles 3 [ set tl (list (list who 1) [2 7]) ]
  report [ (item 0 item 0 tl >= item 0 item 1 tl) and (item 1 tl = [2 7]) and (item 1 item 1 tl = 7) ] of turtles with [ who >= 2 ]
end
to-report lo-items
  clear-turtles
  set h [7 [8 9]]
  set n 0
  let a [1 2 3] let p (list "s" [4 5]) let i 1
  let made (list -0 a h i "c" (item 1 a) (item 1 item 1 p) (item i h) (item 0 item 1 h))
  create-turtles 1 [ set tl [6] set made lput (list tl (item 0 tl) who) made ]
  let out []
  carefully [ let x (list bump (item 9 a) bump) ] [ set out lput (list n error-message) out ]
  carefully [ let x (list (item i a) (item 5 h) bump) ] [ set out lput (list n error-message) out ]
  report (list made out)
end
to-report nv-const
  let w n-values 3 [ 0 ]
  let v n-values 3 [ 0 ]
  set w replace-item 1 w 5
  set v lput 1 v
  let out (list w v n-values 0 [ "a" ] n-values 2.7 [ [1 2] ] n-values 0.5 [ 1 ] n-values 2 [ -> "s" ] n-values 2 [ true ])
  carefully [ let x n-values -1 [ 1 ] ] [ set out lput error-message out ]
  report out
end
to-report item-errors
  let a upto 40 let b [1 2 3] let i -1 let big 1e300 let s "x" let none []
  let out []
  carefully [ let x item -1 a ] [ set out lput error-message out ]
  carefully [ let x item i b ] [ set out lput error-message out ]
  carefully [ let x item 40 a ] [ set out lput error-message out ]
  carefully [ let x item 3 b ] [ set out lput error-message out ]
  carefully [ let x item big a ] [ set out lput error-message out ]
  carefully [ let x item s a ] [ set out lput error-message out ]
  carefully [ let x item -0.5 none ] [ set out lput error-message out ]
  report out
end"#;

/// More rounds than the JIT's default number of runs before it compiles a body (32).
const ROUNDS: usize = 40;

fn yes(m: &mut logos_engine_native::Model, test: &str) -> bool {
    matches!(
        m.report(test),
        Ok(logos_engine_native::Value::Boolean(true))
    )
}

fn error_of(m: &mut logos_engine_native::Model, reporter: &str) -> String {
    match m.report(reporter) {
        Err(e) => e.to_string(),
        Ok(v) => panic!("{reporter} gave {v:?}, expected an error"),
    }
}

#[test]
fn lists_keep_their_items_equality_and_errors() {
    let mut m = blank(CODE);
    for round in 0..ROUNDS {
        let r = |what: &str| format!("round {round}: {what}");
        let check = |m: &mut logos_engine_native::Model, test: &str| {
            if !yes(m, test) {
                let got = test.split(" = ").next().map(|lhs| m.report(lhs));
                panic!("{}: got {got:?}", r(test));
            }
        };
        m.run("set n 0").unwrap();

        // lput and fput on vectors held elsewhere or not.
        check(&mut m, "tree-alias-local = (list 42 40 \"x\" [1] 39)");
        check(&mut m, "tree-alias-outer = [41 40]");
        check(&mut m, "tree-generic = [40 41 41 5 6 39 0]");
        check(
            &mut m,
            "tree-mixed = (list 46 45 0 (list 1 \"s\" [0]) (list 40 \"s\" [0]))",
        );
        check(&mut m, "merge-loop = (list (lput 79 upto 49) upto 50)");
        check(
            &mut m,
            "front-loop = (list (fput -30 from-to 1 50) upto 50)",
        );

        // set G lput x G.
        m.run("set n 0").unwrap();
        check(
            &mut m,
            "g-grow = n-values 100 [ i -> i + 1 ] and g = n-values 100 [ i -> i + 1 ]",
        );
        m.run("set n 0").unwrap();
        check(&mut m, "g-front = n-values 40 [ i -> 40 - i ]");
        check(&mut m, "g-alias = [40 40 40 42 2 1]");
        check(&mut m, "g-short-alias = [[1 2] [1 2 3]]");
        // The item is worked out first, changing g, then g is read.
        m.run("set n 0").unwrap();
        check(&mut m, "g-order = [1 2 99 1]");
        // Not a list: the item first (n 1), then the error, the global left as it was, with
        // the text the same statement gives on a local or as a value.
        m.run("set n 0").unwrap();
        let e = error_of(&mut m, "g-bad");
        check(&mut m, "n = 1 and g = 5");
        let want = error_of(&mut m, "h-bad");
        check(&mut m, "n = 2 and h = 5");
        assert_eq!(
            e.lines().next(),
            want.lines().next(),
            "{}",
            r("g-bad error")
        );
        assert!(
            e.to_lowercase().contains("expected input to be a list"),
            "{}: {e}",
            r("g-bad")
        );
        let e = error_of(&mut m, "g-bad-front");
        check(&mut m, "n = 3 and g = \"abc\"");
        assert!(
            e.to_lowercase().contains("expected input to be a list"),
            "{}: {e}",
            r("g-bad-front")
        );
        check(
            &mut m,
            "first g-caught = 5 and member? \"expected input to be a list\" last g-caught",
        );
        check(&mut m, "g-nested = (list 42 [1 2] \"a\" 41)");

        // remove-duplicates.
        check(
            &mut m,
            "rd-mixed = (list 0 1 \"1\" \"a\" true false [1 2] [0] [[1] \"x\"] [] nobody \"\")",
        );
        check(&mut m, "rd-same rd-mixed");
        check(&mut m, "rd-agents = [10 true true true]");
        check(&mut m, "rd-big = [true true true true true 97 9]");

        // Parts of long lists.
        check(&mut m, "part-flat = [true true true true true true]");
        check(&mut m, "part-walk = [150975 150975]");
        check(
            &mut m,
            "part-change = (list true 101 \"y\" \"x\" 0 \"z\" 7 99 true true true true 40 true false true true true true true 89 89)",
        );
        m.run("set n 0").unwrap();
        check(&mut m, "part-tree = [99 99 3 60 21 80 100]");
        check(&mut m, "length part-errors = 4");

        // item at the edges: an index cut to a whole number, and the errors.
        check(&mut m, "item-edges = (list 0 0 39 1 3 0 1 \"y\" \"a\")");
        check(&mut m, "length item-errors = 7");

        // Items compared, added and found where they are in their lists.
        check(
            &mut m,
            "ic-cmp = [false true false false true true false 2 true true 8 true true 3]",
        );
        check(
            &mut m,
            "map first ic-order = [0 1 1 1] and length ic-order = 4",
        );
        check(&mut m, "ic-turtle = [true]");
        check(
            &mut m,
            "ic-str = [true false true false true false false true true true true true]",
        );
        check(
            &mut m,
            "length ic-str-errors = 3 and ic-str-errors = ic-str-errors-plain",
        );

        // list of inputs read in place, left to right, with the first error stopping the rest.
        check(
            &mut m,
            "first lo-items = (list 0 [1 2 3] [7 [8 9]] 1 \"c\" 2 5 [8 9] 8 (list [6] 6 0))",
        );
        check(&mut m, "map first last lo-items = [1 1]");

        // n-values of a constant: a new list each time, the count cut, the same error.
        check(
            &mut m,
            "but-last nv-const = (list [0 5 0] [0 0 0 1] [] [[1 2] [1 2]] [] [\"s\" \"s\"] [true true])",
        );
        check(
            &mut m,
            "length nv-const = 8 and member? \"negative\" last nv-const",
        );
    }
}

/// The same part errors as NetLogo gives (recorded messages, checked elsewhere against the
/// recordings), here only checked to come out the same on every engine.
#[test]
fn part_errors_read_the_same_every_round() {
    let mut m = blank(CODE);
    let first = format!("{:?}", m.report("part-errors").unwrap());
    for _ in 0..ROUNDS {
        assert_eq!(format!("{:?}", m.report("part-errors").unwrap()), first);
    }
    for text in ["41", "10", "BUT-FIRST", "BUT-LAST"] {
        assert!(first.contains(text), "{text} in {first}");
    }
    let items = format!("{:?}", m.report("item-errors").unwrap());
    for _ in 0..ROUNDS {
        assert_eq!(format!("{:?}", m.report("item-errors").unwrap()), items);
    }
    for text in ["-1", "40", "of length 3", "string"] {
        assert!(items.contains(text), "{text} in {items}");
    }
}

/// The tests above again in child processes, one per engine, as an engine's settings are fixed
/// for a process.
#[test]
fn every_engine_agrees() {
    let exe = std::env::current_exe().unwrap();
    let mut engines: Vec<(&str, Vec<(&str, &str)>)> = vec![
        ("tree", vec![("LOGOS_NATIVE_CLOSURES", "0")]),
        (
            "closures",
            vec![("LOGOS_NATIVE_CLOSURES", "1"), ("LOGOS_JIT", "0")],
        ),
    ];
    if cfg!(feature = "jit") {
        engines.push((
            "machine code at once",
            vec![
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "0"),
                ("LOGOS_JIT_SYNC", "1"),
            ],
        ));
        engines.push((
            "machine code after warming up",
            vec![
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "2"),
                ("LOGOS_JIT_SYNC", "1"),
            ],
        ));
    }
    for (name, env) in engines {
        for test in [
            "lists_keep_their_items_equality_and_errors",
            "part_errors_read_the_same_every_round",
        ] {
            let mut command = std::process::Command::new(&exe);
            command.args(["--exact", test, "--test-threads", "1"]);
            for var in [
                "LOGOS_JIT",
                "LOGOS_NATIVE_CLOSURES",
                "LOGOS_JIT_WARM",
                "LOGOS_JIT_SYNC",
            ] {
                command.env_remove(var);
            }
            let ran = command.envs(env.iter().copied()).output().unwrap();
            let out = String::from_utf8_lossy(&ran.stdout);
            assert!(
                ran.status.success() && out.contains("1 passed"),
                "{name}, {test}: {out} {}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }
    }
}
