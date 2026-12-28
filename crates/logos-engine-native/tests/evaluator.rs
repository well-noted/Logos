//! The evaluator on small programs, compiled with the primitive table NetLogo 7.0.4
//! recorded, so no NetLogo is needed: procedures, `let` and `set`, `if` and `ifelse`,
//! loops, `ask`, `with`, `of`, the order agentsets are visited in, `report`, `stop`, anonymous
//! procedures, lists, strings and math. `the_recorded_random_sequences_run_as_code` runs each
//! sequence of `random.json` as the NetLogo code it was recorded from and compares the result
//! bit for bit.

mod common;

use common::{blank, blank_with, recordings, with_big_stack};
use logos_engine_native::{Interface, Model, Plot, Topology, Value};
use logos_protocol::NlValue;

fn num(model: &mut Model, reporter: &str) -> f64 {
    match model.report(reporter) {
        Ok(Value::Number(n)) => n,
        other => panic!("{reporter}: {other:?}"),
    }
}

fn shown(model: &mut Model, reporter: &str) -> String {
    match model.report(reporter) {
        Ok(v) => logos_engine_native::dump::dump(model.world(), &v, true),
        Err(e) => panic!("{reporter}: {e}"),
    }
}

fn run(model: &mut Model, commands: &str) -> bool {
    model
        .run(commands)
        .unwrap_or_else(|e| panic!("{commands}: {e}"))
}

#[test]
fn procedures_take_inputs_and_report() {
    let mut m = blank(
        "to-report square [x] report x * x end
         to-report fact [n] ifelse n <= 1 [ report 1 ] [ report n * fact (n - 1) ] end
         to-report sign-of [x]
           (ifelse x < 0 [ report -1 ] x = 0 [ report 0 ] [ report 1 ])
         end",
    );
    assert_eq!(num(&mut m, "square 3"), 9.0);
    assert_eq!(num(&mut m, "fact 10"), 3_628_800.0);
    assert_eq!(num(&mut m, "sign-of -4"), -1.0);
    assert_eq!(num(&mut m, "sign-of 0"), 0.0);
    assert_eq!(num(&mut m, "sign-of 7"), 1.0);
    let err = m.report("square \"a\"").unwrap_err().to_string();
    assert_eq!(
        err,
        "* expected input to be a number but got the string \"a\" instead."
    );
}

#[test]
fn let_set_and_globals() {
    let mut m = blank(
        "globals [ total ]
         to go
           let x 1
           set x x + 2
           let [a b] [10 20]
           set total x * a + b
         end",
    );
    run(&mut m, "go");
    assert_eq!(num(&mut m, "total"), 50.0);
    let mut s = blank_with("to go end", &[("speed", Value::Number(3.5))]);
    assert_eq!(num(&mut s, "speed"), 3.5);
    run(&mut s, "clear-all");
    assert_eq!(
        num(&mut s, "speed"),
        3.5,
        "clear-all keeps the interface's values"
    );
}

#[test]
fn loops_and_stop() {
    let mut m = blank(
        "globals [ n ]
         to count-up
           set n 0
           repeat 5 [ set n n + 1 ]
           while [ n < 12 ] [ set n n + 2 ]
           loop [ set n n + 1 if n >= 20 [ stop ] ]
           set n -1
         end
         to go
           if ticks >= 3 [ stop ]
           tick
         end
         to inner if true [ stop ] end
         to outer inner tick end",
    );
    run(&mut m, "count-up");
    assert_eq!(num(&mut m, "n"), 20.0);
    run(&mut m, "reset-ticks");
    assert!(!run(&mut m, "go"));
    assert!(!run(&mut m, "go"));
    assert!(!run(&mut m, "go"));
    assert!(run(&mut m, "go"), "a stop in go stops a forever button");
    assert_eq!(num(&mut m, "ticks"), 3.0);
    // A stop in a procedure that go calls ends only that procedure.
    assert!(!run(&mut m, "outer"));
    assert_eq!(num(&mut m, "ticks"), 4.0);
}

#[test]
fn anonymous_procedures_close_over_their_variables() {
    let mut m = blank(
        "to-report adder [n] report [ x -> x + n ] end
         to-report total-of [xs]
           let t 0
           foreach xs [ x -> set t t + x ]
           report t
         end
         to-report first-even [xs]
           foreach xs [ x -> if x mod 2 = 0 [ report x ] ]
           report false
         end",
    );
    assert_eq!(num(&mut m, "(runresult (adder 5) 10)"), 15.0);
    assert_eq!(shown(&mut m, "map [ x -> x * 2 ] [1 2 3]"), "[2 4 6]");
    assert_eq!(shown(&mut m, "(map + [1 2] [10 20])"), "[11 22]");
    assert_eq!(num(&mut m, "total-of [1 2 3 4]"), 10.0);
    assert_eq!(num(&mut m, "first-even [1 3 4 6]"), 4.0);
    assert_eq!(shown(&mut m, "filter [ x -> x > 1 ] [1 2 3]"), "[2 3]");
    assert_eq!(num(&mut m, "reduce + [1 2 3 4]"), 10.0);
    assert_eq!(shown(&mut m, "sort-by > [3 1 2]"), "[3 2 1]");
    assert_eq!(shown(&mut m, "sort-by [[a b] -> a < b] [3 1 2]"), "[1 2 3]");
    assert_eq!(shown(&mut m, "n-values 4 [ i -> i * i ]"), "[0 1 4 9]");
    assert_eq!(
        shown(&mut m, "[ x -> x + 1 ]"),
        "(anonymous reporter: [ x -> x + 1 ])"
    );
    assert!(
        m.report("(runresult [ [a b] -> a + b ] 1)").is_err(),
        "too few inputs"
    );
}

#[test]
fn lists_and_strings() {
    let mut m = blank("to go end");
    for (reporter, expected) in [
        ("fput 0 [1 2]", "[0 1 2]"),
        ("lput 3 [1 2]", "[1 2 3]"),
        ("first [5 6 7]", "5"),
        ("last \"abc\"", "\"c\""),
        ("but-first [5 6 7]", "[6 7]"),
        ("but-last \"abc\"", "\"ab\""),
        ("item 1 [5 6 7]", "6"),
        ("sublist [1 2 3 4] 1 3", "[2 3]"),
        ("substring \"hello\" 1 3", "\"el\""),
        ("length \"abc\"", "3"),
        ("empty? []", "true"),
        ("word \"a\" 1 [2 \"b\"]", "\"a1[2 b]\""),
        ("member? 2 [1 2]", "true"),
        ("member? \"bc\" \"abc\"", "true"),
        ("position \"b\" \"abc\"", "1"),
        ("position 9 [1 2]", "false"),
        ("remove 2 [1 2 3 2]", "[1 3]"),
        ("remove-item 1 [1 2 3]", "[1 3]"),
        ("remove-duplicates [1 1 2 1 3]", "[1 2 3]"),
        ("replace-item 0 [1 2] 9", "[9 2]"),
        ("insert-item 1 [1 2] 9", "[1 9 2]"),
        ("reverse \"abc\"", "\"cba\""),
        ("(sentence [1 2] 3 [4])", "[1 2 3 4]"),
        ("sort [3 1 2]", "[1 2 3]"),
        ("sort [\"b\" \"a\"]", "[\"a\" \"b\"]"),
        ("max [1 5 3]", "5"),
        ("min [4 2 8]", "2"),
        ("mean [1 2 3 4]", "2.5"),
        ("median [3 1 2 10]", "2.5"),
        ("sum [1 2 3]", "6"),
        ("variance [1 2 3 4]", "1.6666666666666667"),
        ("range 3", "[0 1 2]"),
        ("(range 1 2 0.25)", "[1 1.25 1.5 1.75]"),
        ("(list 1 \"a\" true nobody)", "[1 \"a\" true nobody]"),
        ("[1 [2 3] -4 red]", "[1 [2 3] -4 15]"),
    ] {
        assert_eq!(shown(&mut m, reporter), expected, "{reporter}");
    }
    assert!(m.report("first []").is_err());
    assert!(m.report("item 5 [1 2]").is_err());
}

#[test]
fn math_and_logic() {
    let mut m = blank("to go end");
    for (reporter, expected) in [
        ("7 mod 3", 1.0),
        ("-7 mod 3", 2.0),
        ("remainder -7 3", -1.0),
        ("round 2.5", 3.0),
        ("round -2.5", -2.0),
        ("precision 1.23456 2", 1.23),
        ("abs -3", 3.0),
        ("sqrt 16", 4.0),
        ("2 ^ 10", 1024.0),
        ("ln 1", 0.0),
        ("sin 90", 1.0),
        ("cos 0", 1.0),
        ("atan 1 0", 90.0),
        ("atan 0 -1", 180.0),
        ("int -3.7", -3.0),
        ("floor -3.5", -4.0),
        ("ceiling 3.2", 4.0),
        ("subtract-headings 10 350", 20.0),
        ("(- 5)", -5.0),
        ("2 + 3 * 4", 14.0),
        ("(2 + 3) * 4", 20.0),
        ("scale-color red 5 0 10", 15.0),
        ("pi", std::f64::consts::PI),
    ] {
        assert_eq!(num(&mut m, reporter), expected, "{reporter}");
    }
    for (reporter, expected) in [
        ("1 < 2 and 2 < 3", "true"),
        ("1 > 2 or 2 > 3", "false"),
        ("not (1 = 1)", "false"),
        ("true xor true", "false"),
        ("\"a\" < \"b\"", "true"),
        ("[1 2] = [1 2]", "true"),
        ("nobody = nobody", "true"),
        ("is-number? 3", "true"),
        ("is-string? 3", "false"),
    ] {
        assert_eq!(shown(&mut m, reporter), expected, "{reporter}");
    }
    assert_eq!(
        m.report("1 / 0").unwrap_err().to_string(),
        "Division by zero."
    );
    // `and` doesn't run its second input when the first is false...
    assert_eq!(
        shown(&mut m, "false and (1 / (count turtles) = 1)"),
        "false"
    );
    // ...but NetLogo's compiler runs a constant `1 / 0` while it compiles, so it never gets that
    // far (`fuzz_class_b.rs`).
    assert_eq!(
        m.report("false and (1 / 0 = 1)").unwrap_err().to_string(),
        "Division by zero."
    );
}

#[test]
fn agents_ask_with_of() {
    let mut m = blank(
        "turtles-own [ energy ]
         patches-own [ heat ]
         to setup
           clear-all
           create-turtles 10 [ set energy who * 2 ]
         end
         to kill-some
           ask turtles with [ who < 3 ] [ die ]
           ask turtle 5 [ die set energy 1 ]
         end",
    );
    run(&mut m, "setup");
    assert_eq!(num(&mut m, "count turtles"), 10.0);
    assert_eq!(num(&mut m, "count turtles with [ energy > 10 ]"), 4.0);
    assert_eq!(
        shown(&mut m, "sort [energy] of turtles"),
        "[0 2 4 6 8 10 12 14 16 18]"
    );
    assert_eq!(num(&mut m, "[energy] of turtle 3"), 6.0);
    run(&mut m, "ask turtle 3 [ set energy 100 ]");
    assert_eq!(num(&mut m, "[energy] of turtle 3"), 100.0);
    run(
        &mut m,
        "ask turtle 0 [ ask turtle 1 [ set energy [energy] of myself + 1 ] ]",
    );
    assert_eq!(num(&mut m, "[energy] of turtle 1"), 1.0);
    assert_eq!(num(&mut m, "[count other turtles] of turtle 0"), 9.0);
    assert_eq!(shown(&mut m, "[who] of max-one-of turtles [energy]"), "3");
    assert_eq!(shown(&mut m, "all? turtles [ energy >= 0 ]"), "true");
    assert_eq!(
        shown(&mut m, "any? turtles with [ energy > 1000 ]"),
        "false"
    );
    assert_eq!(
        shown(&mut m, "sort [who] of turtles with-max [energy]"),
        "[3]"
    );
    // A turtle sets the patch it is on.
    run(&mut m, "ask turtle 4 [ set heat 7 set pcolor red ]");
    assert_eq!(num(&mut m, "[heat] of patch 0 0"), 7.0);
    assert_eq!(num(&mut m, "[pcolor] of patch 0 0"), 15.0);
    run(&mut m, "kill-some");
    assert_eq!(num(&mut m, "count turtles"), 6.0);
    assert_eq!(shown(&mut m, "turtle 5"), "nobody");
    assert_eq!(shown(&mut m, "[who] of turtle 6"), "6");
    assert_eq!(shown(&mut m, "turtle 6"), "(turtle 6)");
}

#[test]
fn turtles_move_and_patches_hold_them() {
    let mut m = blank(
        "breed [ wolves wolf ]
         to setup
           clear-all
           ask patch 0 0 [ sprout 2 [ set heading 0 ] ]
           create-wolves 1 [ set heading 90 ]
         end",
    );
    run(&mut m, "setup");
    assert_eq!(num(&mut m, "count turtles-on patch 0 0"), 3.0);
    assert_eq!(num(&mut m, "count wolves-on patch 0 0"), 1.0);
    let origin = m.world().patch(0, 0).unwrap();
    let here = |m: &Model| -> Vec<u64> {
        m.world()
            .turtles_on(origin)
            .iter()
            .map(|w| u64::from(w.0))
            .collect()
    };
    assert_eq!(here(&m), [0, 1, 2]);
    run(&mut m, "ask turtle 0 [ fd 1 ]");
    assert_eq!(num(&mut m, "[ycor] of turtle 0"), 1.0);
    assert_eq!(num(&mut m, "[xcor] of turtle 0"), 0.0);
    // The turtles on a patch are in the order they arrived.
    run(&mut m, "ask turtle 0 [ fd -1 ] ask turtle 1 [ fd 1 fd -1 ]");
    assert_eq!(here(&m), [2, 0, 1]);
    run(&mut m, "ask turtle 2 [ fd 3 ]");
    assert_eq!(shown(&mut m, "[patch-here] of turtle 2"), "(patch 3 0)");
    run(&mut m, "ask turtle 2 [ setxy 16.4 0 set xcor 17 ]");
    assert_eq!(num(&mut m, "[xcor] of turtle 2"), -16.0);
    assert_eq!(shown(&mut m, "[breed] of turtle 2"), "wolves");
    assert_eq!(shown(&mut m, "wolf 2"), "(wolf 2)");
    // A turtle of another breed is an error, as in NetLogo (recorded: `who-numbers` in the
    // native bridge's `tests/primitives.rs`).
    assert_eq!(
        m.report("wolf 0").unwrap_err().to_string(),
        "turtle 0 is not a WOLF"
    );
    assert_eq!(num(&mut m, "[distancexy 0 0] of turtle 2"), 16.0);
    assert_eq!(num(&mut m, "[towardsxy 0 1] of turtle 0"), 0.0);
    assert_eq!(num(&mut m, "count [neighbors] of patch 0 0"), 8.0);
    assert_eq!(num(&mut m, "count [neighbors4] of patch 16 16"), 4.0);
    run(&mut m, "ask turtle 0 [ hatch 2 [ set heading 180 ] ]");
    assert_eq!(num(&mut m, "count turtles"), 5.0);
    assert_eq!(num(&mut m, "[heading] of turtle 4"), 180.0);
}

#[test]
fn printing_errors_and_carefully() {
    let mut m = blank(
        "globals [ message zero ]
         to go
           print 1.5
           show \"a\"
           type 3 write \"b\" print \"\"
           carefully [ print 1 / zero ] [ set message error-message ]
         end",
    );
    run(&mut m, "go");
    // `write` puts a space before the value (the NetLogo Dictionary; NetLogo 7.0.4's output
    // area in the native bridge's `tests/world_files.rs`).
    assert_eq!(m.output(), "1.5\nobserver: \"a\"\n3 \"b\"\n");
    assert_eq!(shown(&mut m, "message"), "\"Division by zero.\"");
    assert_eq!(
        m.run("ask turtles [ fd 1 ] fd 1").unwrap_err().to_string(),
        "You can't use FD in an observer context, because FD is turtle-only."
    );
}

#[test]
fn unsupported_primitives_are_listed_and_fail_when_run() {
    let mut m = blank(
        "to setup crt 2 __hubnet-create-client end
         to fine crt 1 end",
    );
    let names: Vec<&str> = m.unsupported().iter().map(|u| u.name.as_str()).collect();
    assert_eq!(names, ["__hubnet-create-client"]);
    run(&mut m, "fine");
    let err = m.run("setup").unwrap_err().to_string();
    assert!(
        err.contains("__HUBNET-CREATE-CLIENT is not supported"),
        "{err}"
    );
}

#[test]
fn the_mouse_reports_what_netlogo_reports_without_a_view() {
    let mut m = blank(
        "to-report clicked report ifelse-value mouse-down? and mouse-inside? \
         [ list mouse-xcor mouse-ycor ] [ \"none\" ] end",
    );
    assert!(m.unsupported().is_empty());
    assert_eq!(
        shown(&mut m, "(list mouse-down? mouse-inside?)"),
        "[false false]"
    );
    assert_eq!(num(&mut m, "mouse-xcor"), 0.0);
    assert_eq!(num(&mut m, "mouse-ycor"), 0.0);
    assert_eq!(shown(&mut m, "clicked"), "\"none\"");
}

/// The who numbers of a turtle agentset, in the set's own order.
fn whos(m: &mut Model, reporter: &str) -> Vec<u64> {
    match m.report(reporter) {
        Ok(Value::AgentSet(logos_engine_native::AgentSet::TurtleList(whos))) => {
            whos.iter().map(|w| u64::from(w.0)).collect()
        }
        other => panic!("{reporter}: {other:?}"),
    }
}

/// Links of each kind and breed, and what a turtle finds along them: an undirected link can be
/// travelled both ways, the primitives without a breed in their name see every breed, and a
/// turtle's links (and neighbors) come in the order they were made at it (`tests/link_order.rs`).
#[test]
fn links_connect_turtles() {
    // NetLogo refuses links of no breed beside links of a breed, so every link has one.
    let mut m = blank(
        "directed-link-breed [ roads road ]
         undirected-link-breed [ friendships friendship ]
         links-own [ weight ]
         to setup
           clear-all
           crt 5
           ask turtle 2 [ create-friendships-with other turtles with [ who < 4 ] [ set weight 1 ] ]
           ask turtle 4 [ create-road-to turtle 0 create-road-from turtle 1 ]
           ask turtle 3 [ create-friendship-with turtle 0 ]
         end",
    );
    run(&mut m, "setup");
    assert_eq!(num(&mut m, "count links"), 6.0);
    assert_eq!(num(&mut m, "count roads"), 2.0);
    // An undirected link's first end is the lower who number, whichever turtle made it.
    assert_eq!(shown(&mut m, "friendship 3 2"), "(friendship 2 3)");
    assert_eq!(num(&mut m, "[[who] of end1] of friendship 3 2"), 2.0);
    assert_eq!(num(&mut m, "[weight] of friendship 0 2"), 1.0);
    assert_eq!(shown(&mut m, "road 0 4"), "nobody");
    assert_eq!(shown(&mut m, "road 4 0"), "(road 4 0)");
    assert_eq!(whos(&mut m, "[link-neighbors] of turtle 0"), [2, 4, 3]);
    // In the order `create-friendships-with` made them, its shuffle of turtles 0, 1 and 3.
    assert_eq!(whos(&mut m, "[link-neighbors] of turtle 2"), [3, 1, 0]);
    assert_eq!(whos(&mut m, "[friendship-neighbors] of turtle 0"), [2, 3]);
    assert_eq!(whos(&mut m, "[in-link-neighbors] of turtle 4"), [1]);
    assert_eq!(whos(&mut m, "[out-link-neighbors] of turtle 4"), [0]);
    assert_eq!(whos(&mut m, "[out-road-neighbors] of turtle 1"), [4]);
    assert_eq!(whos(&mut m, "[in-link-neighbors] of turtle 0"), [2, 4, 3]);
    assert_eq!(whos(&mut m, "[out-link-neighbors] of turtle 0"), [2, 3]);
    let yes = |m: &mut Model, r: &str| shown(m, r) == "true";
    assert!(yes(&mut m, "[link-neighbor? turtle 4] of turtle 0"));
    assert!(yes(&mut m, "[in-link-neighbor? turtle 4] of turtle 0"));
    assert!(!yes(&mut m, "[out-link-neighbor? turtle 4] of turtle 0"));
    assert!(!yes(&mut m, "[link-neighbor? turtle 1] of turtle 0"));
    assert!(yes(&mut m, "[road-neighbor? turtle 4] of turtle 1"));
    assert_eq!(num(&mut m, "[count my-links] of turtle 0"), 3.0);
    assert_eq!(num(&mut m, "[count my-out-links] of turtle 0"), 2.0);
    assert_eq!(num(&mut m, "[count my-in-links] of turtle 0"), 3.0);
    assert_eq!(num(&mut m, "[count my-roads] of turtle 4"), 2.0);
    assert_eq!(num(&mut m, "[count my-in-roads] of turtle 4"), 1.0);
    assert_eq!(
        shown(&mut m, "[link-with turtle 4] of turtle 0"),
        "(road 4 0)"
    );
    assert_eq!(
        shown(&mut m, "[in-link-from turtle 4] of turtle 0"),
        "(road 4 0)"
    );
    assert_eq!(
        shown(&mut m, "[out-link-to turtle 4] of turtle 0"),
        "nobody"
    );
    assert_eq!(
        shown(&mut m, "[friendship-with turtle 3] of turtle 0"),
        "(friendship 0 3)"
    );
    assert_eq!(whos(&mut m, "[both-ends] of friendship 0 2"), [0, 2]);
    // `other-end`: the end that is neither the link nor the turtle asking it.
    assert_eq!(
        num(
            &mut m,
            "[[[who] of other-end] of friendship 0 2] of turtle 0"
        ),
        2.0
    );
    assert_eq!(
        num(
            &mut m,
            "[[[who] of other-end] of turtle 2] of friendship 0 2"
        ),
        0.0
    );
    assert!(yes(&mut m, "is-directed-link? road 4 0"));
    assert!(yes(&mut m, "is-undirected-link? friendship 0 2"));
    assert!(!yes(&mut m, "is-directed-link? turtle 0"));
    assert!(yes(&mut m, "is-road? road 4 0"));
    assert_eq!(num(&mut m, "count link-set [my-links] of turtles"), 6.0);
    assert_eq!(
        num(
            &mut m,
            "count (link-set friendship 0 2 nobody (list friendship 0 2))"
        ),
        1.0
    );
    run(&mut m, "ask turtle 0 [ setxy 3 4 ]");
    assert_eq!(num(&mut m, "[link-length] of friendship 0 2"), 5.0);
    let h = num(&mut m, "[link-heading] of friendship 0 2");
    assert!((h - 216.869_897_645_844).abs() < 1e-9, "{h}");
    run(&mut m, "ask friendship 0 2 [ hide-link ]");
    assert!(yes(&mut m, "[hidden?] of friendship 0 2"));
    // A link that exists already isn't made again, a turtle can't link to itself, a breed's
    // links keep its direction, and links of no breed can't join links of a breed.
    run(&mut m, "ask turtle 0 [ create-friendship-with turtle 2 ]");
    assert_eq!(num(&mut m, "count links"), 6.0);
    let err = m
        .run("ask turtle 0 [ create-friendship-with self ]")
        .unwrap_err();
    assert_eq!(err.to_string(), "A turtle cannot link to itself.");
    assert!(m.run("ask turtle 0 [ create-link-to turtle 1 ]").is_err());
    assert!(m.run("ask turtle 0 [ create-road-with turtle 1 ]").is_err());
    // A turtle that dies takes its links with it.
    run(&mut m, "ask turtle 2 [ die ]");
    assert_eq!(num(&mut m, "count links"), 3.0);
    assert_eq!(shown(&mut m, "friendship 0 2"), "nobody");
    run(&mut m, "ask links [ die ]");
    assert_eq!(num(&mut m, "count links"), 0.0);
}

/// `layout-circle` from a list starts at the top and goes clockwise; the draws of
/// `create-links-with` (two shuffles) and `layout-spring` (a shuffle and two for the nudge),
/// which Team Assembly and Preferential Attachment match their recordings with; and one step
/// of `layout-spring` pulling two linked turtles together, no further than the step limit.
#[test]
fn layouts_and_the_draws_links_make() {
    let mut m = blank(
        "globals [ x y ]
         to setup clear-all crt 5 end",
    );
    run(&mut m, "setup layout-circle (sort turtles) 10");
    let xy = |m: &mut Model, who: u64| {
        (
            num(m, &format!("[xcor] of turtle {who}")),
            num(m, &format!("[ycor] of turtle {who}")),
        )
    };
    assert_eq!(xy(&mut m, 0), (0.0, 10.0));
    assert_eq!(num(&mut m, "[heading] of turtle 1"), 72.0);
    assert_eq!(num(&mut m, "[heading] of turtle 4"), 288.0);
    run(&mut m, "layout-circle (list turtle 3 patch 0 0 turtle 1) 4");
    assert_eq!(xy(&mut m, 3), (0.0, 4.0));
    assert_eq!(xy(&mut m, 1), (0.0, -4.0));

    run(
        &mut m,
        "setup random-seed 1
         let a [who] of turtles with [ who > 0 ]
         let b [who] of turtles with [ who > 0 ]
         set y random-float 1",
    );
    let two_shuffles = num(&mut m, "y");
    run(
        &mut m,
        "setup random-seed 1
         ask turtle 0 [ create-links-with other turtles [ set color red ] ]
         set x random-float 1",
    );
    assert_eq!(num(&mut m, "x"), two_shuffles);
    assert_eq!(num(&mut m, "count links with [ color = red ]"), 4.0);

    run(
        &mut m,
        "layout-circle turtles 5
         random-seed 2 layout-spring turtles links 0.2 5 1 set x random-float 1
         random-seed 2 let a [who] of turtles let b random-float 1 let c random-float 1
         set y random-float 1",
    );
    assert_eq!(num(&mut m, "x"), num(&mut m, "y"));

    run(
        &mut m,
        "clear-all crt 2
         ask turtle 0 [ setxy -5 0 create-link-with turtle 1 ]
         ask turtle 1 [ setxy 5 0 ]
         layout-spring turtles links 1 2 0",
    );
    // The force is 8, more than the limit of (33 + 33) / 50 along an axis.
    let (x0, _) = xy(&mut m, 0);
    let (x1, y1) = xy(&mut m, 1);
    assert!((x0 + 3.68).abs() < 1e-8, "{x0}");
    assert!((x1 - 3.68).abs() < 1e-8, "{x1}");
    assert!(y1.abs() < 1e-8, "{y1}");
}

/// What the recordings showed about draws: plots draw from a generator of their own,
/// `max-one-of` draws once even for a single winner, and `one-of (... with [...])` takes the
/// first agent of a shuffled order that passes.
#[test]
fn draws_as_the_recordings_show() {
    let code = "globals [ seen first-agent shuffled-first ]
                turtles-own [ energy ]
                to setup clear-all crt 20 [ set energy who ] reset-ticks end";
    let plotted = Interface {
        globals: Vec::new(),
        plots: vec![Plot {
            update: "set seen sum [energy] of turtles".into(),
            ..Plot::default()
        }],
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    let mut with_plot = Model::new(common::language(), &[code], &plotted, topology, 0).unwrap();
    let mut without = blank(code);
    for m in [&mut with_plot, &mut without] {
        run(m, "random-seed 7 setup");
    }
    // The plot ran (it set `seen`) without moving the model's generator.
    assert_eq!(num(&mut with_plot, "seen"), 190.0);
    assert_eq!(num(&mut without, "seen"), 0.0);
    assert_eq!(
        num(&mut with_plot, "random 1000000"),
        num(&mut without, "random 1000000")
    );
    // One draw for a single winner, as `one-of [1]` makes.
    run(
        &mut without,
        "random-seed 3 let w max-one-of turtles [energy] set seen random-float 1",
    );
    let after_max = num(&mut without, "seen");
    run(
        &mut without,
        "random-seed 3 let w one-of [1] set seen random-float 1",
    );
    assert_eq!(after_max, num(&mut without, "seen"));
    // `one-of turtles with [true]` is the first turtle of the shuffled order `of` uses.
    run(
        &mut without,
        "random-seed 5 set first-agent one-of turtles with [ true ]
         random-seed 5 set shuffled-first first [self] of turtles",
    );
    assert_eq!(shown(&mut without, "first-agent = shuffled-first"), "true");
}

/// `in-radius` finds agents patch by patch, in patch order for larger radii, each patch's
/// turtles in the order they arrived; `towards` takes the shorter way across a wrapping edge.
#[test]
fn in_radius_order_and_towards() {
    let mut m = blank(
        "to setup
           clear-all
           crt 4
           ask turtle 0 [ setxy 1 -2 ]
           ask turtle 1 [ setxy -1 2 ]
           ask turtle 2 [ setxy 0 0 ]
           ask turtle 3 [ setxy 2 2 ]
         end",
    );
    run(&mut m, "setup");
    let order = |m: &mut Model, reporter: &str| -> Vec<u64> {
        match m.report(reporter).unwrap() {
            Value::AgentSet(logos_engine_native::AgentSet::TurtleList(whos)) => {
                whos.iter().map(|w| u64::from(w.0)).collect()
            }
            other => panic!("{other:?}"),
        }
    };
    // Radius 5: the square around the agent in patch order, top row first.
    assert_eq!(
        order(&mut m, "[turtles in-radius 5] of turtle 2"),
        [1, 3, 2, 0]
    );
    // Radius 1: the agent's patch, then its neighbors from north going clockwise.
    run(
        &mut m,
        "ask turtle 0 [ setxy 1 0 ] ask turtle 1 [ setxy 0 1 ]",
    );
    assert_eq!(
        order(&mut m, "[turtles in-radius 1] of turtle 2"),
        [2, 1, 0]
    );
    assert_eq!(num(&mut m, "[towardsxy 0 5] of turtle 2"), 0.0);
    assert_eq!(num(&mut m, "[towardsxy -5 0] of turtle 2"), 270.0);
    run(&mut m, "ask turtle 3 [ setxy 15 0 ]");
    assert_eq!(num(&mut m, "[towardsxy -15 0] of turtle 3"), 90.0);
    assert_eq!(num(&mut m, "[distancexy -15 0] of turtle 3"), 3.0);
    let h = num(&mut m, "[towardsxy 3 3] of turtle 2");
    assert!((h - 45.0).abs() < 1e-12, "{h}");
}

/// Beyond radius 2 `in-radius` visits the patches of a square around the agent in patch order,
/// whether the square lies wholly in the world (taken without sorting) or reaches an edge or
/// wraps (sorted, each patch once): with one turtle on each patch, made in patch order, the
/// turtles found come back in the order they were made, in a world of 9 by 9 that wraps, one
/// that doesn't, and one narrower than the search.
#[test]
fn in_radius_beyond_two_is_in_patch_order_everywhere() {
    for (wraps, size) in [(true, 4), (false, 4), (true, 1)] {
        let topology = Topology::new((-size, size), (-size, size), wraps, wraps).unwrap();
        let code = "to setup clear-all foreach sort patches [ p -> ask p [ sprout 1 ] ] end";
        let mut m = Model::new(
            common::language(),
            &[code],
            &Interface::default(),
            topology,
            0,
        )
        .unwrap();
        run(&mut m, "setup");
        let turtles = (2 * size + 1) * (2 * size + 1);
        for radius in ["2.5", "3", "4.5", "6"] {
            for who in 0..turtles {
                let found: Vec<i64> = match m
                    .report(&format!("[turtles in-radius {radius}] of turtle {who}"))
                    .unwrap()
                {
                    Value::AgentSet(logos_engine_native::AgentSet::TurtleList(whos)) => {
                        whos.iter().map(|w| i64::from(w.0)).collect()
                    }
                    other => panic!("{other:?}"),
                };
                let mut sorted = found.clone();
                sorted.sort();
                sorted.dedup();
                assert_eq!(
                    found, sorted,
                    "wraps {wraps}, size {size}, radius {radius}, turtle {who}"
                );
                assert!(found.contains(&i64::from(who)));
            }
        }
    }
}

/// `diffuse` shares a patch's amount among its eight neighbors, and in a world that doesn't
/// wrap the shares past the edge stay with the patch, so the total is kept.
#[test]
fn diffuse_shares_and_keeps_the_total() {
    let mut m = blank(
        "patches-own [ heat ]
         to setup clear-all ask patch 0 0 [ set heat 8 ] diffuse heat 0.5 end",
    );
    run(&mut m, "setup");
    assert_eq!(num(&mut m, "[heat] of patch 0 0"), 4.0);
    assert_eq!(num(&mut m, "[heat] of patch 1 1"), 0.5);
    assert_eq!(num(&mut m, "[heat] of patch 0 -1"), 0.5);
    assert_eq!(num(&mut m, "sum [heat] of patches"), 8.0);
    let topology = Topology::new((-2, 2), (-2, 2), false, false).unwrap();
    let mut b = Model::new(
        common::language(),
        &["patches-own [ heat ] to setup ask patch -2 2 [ set heat 8 ] diffuse heat 0.5 end"],
        &Interface::default(),
        topology,
        0,
    )
    .unwrap();
    run(&mut b, "setup");
    // A corner has three neighbors: it keeps its own half and the five shares that would
    // have left the world.
    assert_eq!(num(&mut b, "[heat] of patch -2 2"), 6.5);
    assert_eq!(num(&mut b, "[heat] of patch -1 1"), 0.5);
    assert_eq!(num(&mut b, "sum [heat] of patches"), 8.0);
}

/// NetLogo's compiler replaces some combinations of primitives with one that works another way
/// (`compile::rewrite`), and the engine has to draw, run conditions and order agentsets as
/// those do. What each does is how NetLogo 7.0.4's compiler treats them; no recording
/// checks these cases.
#[test]
fn compiler_replacements_draw_and_order_as_netlogo() {
    let mut m = blank(
        "globals [ calls g ]
         patches-own [ v ]
         to-report check set calls lput who calls report true end
         to-report column-of [x] report [pycor] of max-one-of patches with [pxcor = x] [0] end
         to-report column-by-let let x 0 report [pycor] of max-one-of patches with [pxcor = x] [0] end
         to-report row-by-let let y 0 report [pxcor] of max-one-of patches with [pycor = y] [0] end",
    );
    // The number drawn after some commands, which shows whether they drew.
    let next = |m: &mut Model, commands: &str| -> f64 {
        run(m, &format!("clear-all random-seed 11 {commands}"));
        num(m, "random 1000000")
    };
    // An empty command block is dropped, so the new turtles aren't shuffled.
    let plain = next(&mut m, "crt 5");
    assert_eq!(next(&mut m, "crt 5 []"), plain);
    assert_ne!(next(&mut m, "crt 5 [ set g 1 ]"), plain);
    assert_eq!(next(&mut m, "cro 5 []"), next(&mut m, "cro 5"));
    assert_eq!(
        next(&mut m, "ask patch 0 0 [ sprout 3 [] ]"),
        next(&mut m, "ask patch 0 0 [ sprout 3 ]")
    );
    assert_eq!(
        next(&mut m, "crt 1 ask turtle 0 [ hatch 3 [] ]"),
        next(&mut m, "crt 1 ask turtle 0 [ hatch 3 ]")
    );

    // `sum [v] of neighbors` for a patch variable doesn't shuffle the neighbors, and adds their
    // values in their order: north, east, south, west, then the corners.
    let quiet = next(&mut m, "");
    assert_eq!(
        next(&mut m, "set g [sum [pxcor] of neighbors] of patch 1 1"),
        quiet
    );
    assert_eq!(num(&mut m, "g"), 8.0);
    assert_ne!(
        next(&mut m, "set g [sum [pxcor + 0] of neighbors] of patch 1 1"),
        quiet
    );
    assert_eq!(
        next(&mut m, "set g [sum [pxcor] of neighbors4] of patch 1 1"),
        quiet
    );
    assert_eq!(num(&mut m, "g"), 4.0);
    run(
        &mut m,
        "clear-all
         ask patch 0 1 [ set v 9007199254740992 ] ask patch 1 0 [ set v 1 ]
         ask patch 0 -1 [ set v -9007199254740992 ] ask patch -1 0 [ set v 1 ]",
    );
    // 2^53 + 1 rounds back to 2^53, so only this order of additions gives 1.
    assert_eq!(num(&mut m, "[sum [v] of neighbors] of patch 0 0"), 1.0);
    let err = m
        .report("[sum [plabel] of neighbors] of patch 0 0")
        .unwrap_err()
        .to_string();
    assert_eq!(
        err,
        "Can't find the sum of a list that contains non-numbers: \"\" is a string."
    );
    // `sum` of a list passes over what isn't a number.
    assert_eq!(num(&mut m, "sum [plabel] of patches"), 0.0);

    // `any?` of `with` stops at the first agent that passes, as does `count ... with` compared
    // with 0; `other` doesn't run the condition for the agent itself.
    run(&mut m, "clear-all crt 5");
    let calls = |m: &mut Model, commands: &str| -> String {
        run(m, &format!("set calls [] {commands}"));
        shown(m, "calls")
    };
    assert_eq!(calls(&mut m, "set g any? turtles with [check]"), "[0]");
    assert_eq!(calls(&mut m, "set g count turtles with [check] > 0"), "[0]");
    assert_eq!(calls(&mut m, "set g 0 < count turtles with [check]"), "[0]");
    assert_eq!(
        calls(&mut m, "set g count turtles with [check] != 0"),
        "[0]"
    );
    assert_eq!(calls(&mut m, "set g count turtles with [check] = 0"), "[0]");
    assert_eq!(shown(&mut m, "g"), "false");
    assert_eq!(
        calls(&mut m, "set g count turtles with [check] = 1"),
        "[0 1 2 3 4]"
    );
    assert_eq!(
        calls(
            &mut m,
            "ask turtle 2 [ set g count other turtles with [check] ]"
        ),
        "[0 1 3 4]"
    );
    assert_eq!(
        calls(
            &mut m,
            "ask turtle 2 [ set g count (other turtles) with [check] ]"
        ),
        "[0 1 3 4]"
    );
    assert_eq!(
        calls(
            &mut m,
            "ask turtle 0 [ set g any? other turtles with [check] ]"
        ),
        "[1]"
    );
    // `one-of` of `other ... with` isn't the shuffled search: every other turtle is checked.
    assert_eq!(
        calls(
            &mut m,
            "ask turtle 2 [ set g one-of (other turtles) with [check] ]"
        ),
        "[0 1 3 4]"
    );
    calls(&mut m, "set g one-of turtles with [check]");
    assert_eq!(num(&mut m, "length calls"), 1.0);

    // `patches with [pxcor = x]` is the column from bottom to top when `x` is a number, a
    // global or an input, and in patch order (top to bottom) when it is a `let` variable. The
    // one draw of `max-one-of` among tied patches shows the order.
    let mut differ = false;
    for seed in 1..=5 {
        let after_seed = |m: &mut Model, reporter: &str| -> f64 {
            run(m, &format!("random-seed {seed}"));
            num(m, reporter)
        };
        let constant = after_seed(&mut m, "[pycor] of max-one-of patches with [pxcor = 0] [0]");
        assert_eq!(after_seed(&mut m, "column-of 0"), constant);
        run(&mut m, "set g 0");
        assert_eq!(
            after_seed(&mut m, "[pycor] of max-one-of patches with [g = pxcor] [0]"),
            constant
        );
        let by_let = after_seed(&mut m, "column-by-let");
        assert_eq!(constant + by_let, 0.0, "seed {seed}");
        differ |= constant != by_let;
        // A row is in patch order either way.
        assert_eq!(
            after_seed(&mut m, "[pxcor] of max-one-of patches with [pycor = 0] [0]"),
            after_seed(&mut m, "row-by-let")
        );
    }
    assert!(differ);
    assert_eq!(num(&mut m, "count patches with [pxcor = 0.5]"), 0.0);
    assert_eq!(num(&mut m, "count patches with [pxcor = 40]"), 0.0);
    assert_eq!(num(&mut m, "count patches with [pxcor = -16]"), 33.0);
}

/// `run` and `runresult` with a string compile it with the model's declarations and run it
/// as the agent running them, as Sugarscape 3 runs the procedure its chooser names.
#[test]
fn run_and_runresult_take_strings() {
    let mut m = blank(
        "globals [ style ] turtles-own [ energy ]
         to paint set color red end
         to-report double [x] report 2 * x end
         to setup clear-all crt 2 [ set energy who + 1 ] set style \"paint\" end",
    );
    run(&mut m, "setup ask turtles [ run style ]");
    assert_eq!(num(&mut m, "count turtles with [ color = red ]"), 2.0);
    assert_eq!(num(&mut m, "runresult \"double 21\""), 42.0);
    assert_eq!(num(&mut m, "[runresult \"energy * 10\"] of turtle 1"), 20.0);
    run(&mut m, "run \"set style 7\"");
    assert_eq!(num(&mut m, "style"), 7.0);
    // Text that doesn't compile, or uses a primitive the engine lacks, fails when it runs.
    assert!(m.run("run \"fd\"").is_err());
    let err = m
        .run("run \"__hubnet-create-client\"")
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("__HUBNET-CREATE-CLIENT is not supported"),
        "{err}"
    );
}

/// `read-from-string` and `file-read` read numbers, strings, booleans, `nobody` and lists; a
/// file is found in the model's folder and read on from where the last read ended.
/// `file-write`, `file-print`, `file-type` and `file-show` add to the current file as `write`,
/// `print`, `type` and `show` print (`file-write` puts a space first), and `file-delete`
/// deletes a file, an error when there is none.
#[test]
fn files_are_written_as_print_writes() {
    let mut m = blank("globals [ a ]");
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("logos-file-write");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("out.txt"),
        "kept
",
    )
    .unwrap();
    m.set_directory(&dir);
    run(
        &mut m,
        "file-open \"out.txt\"
         file-write \"a\" file-write 1.5 file-print \"\" file-type [1 \"b\"] file-print \" c\"
         file-show \"d\" file-close",
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("out.txt")).unwrap(),
        "kept
 \"a\" 1.5
[1 b] c
observer: \"d\"
"
    );
    run(&mut m, "file-delete \"out.txt\"");
    assert!(!dir.join("out.txt").exists());
    assert!(m.run("file-delete \"out.txt\"").is_err());
    assert!(m.run("file-print 1").is_err(), "no file is open");
}

/// `set-current-directory` moves where file names are found, a relative folder from the current
/// one, as NetLogo 7.0.4 does (measured with the same folders: `sub`, then `sub2` in it, then
/// `..`, and a file written there).
#[test]
fn set_current_directory_moves_where_files_are_found() {
    let mut m = blank("globals [ a ]");
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("logos-current-directory");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub").join("sub2")).unwrap();
    std::fs::write(dir.join("top.txt"), "1").unwrap();
    std::fs::write(dir.join("sub").join("x.txt"), "1").unwrap();
    std::fs::write(dir.join("sub").join("sub2").join("y.txt"), "1").unwrap();
    m.set_directory(&dir);
    let exists = |m: &mut Model, f: &str| shown(m, &format!("file-exists? \"{f}\""));
    assert_eq!(exists(&mut m, "top.txt"), "true");
    assert_eq!(exists(&mut m, "x.txt"), "false");
    run(&mut m, "set-current-directory \"sub\"");
    assert_eq!(exists(&mut m, "x.txt"), "true");
    assert_eq!(exists(&mut m, "top.txt"), "false");
    assert_eq!(exists(&mut m, "sub2/y.txt"), "true");
    run(&mut m, "set-current-directory \"sub2\"");
    assert_eq!(exists(&mut m, "y.txt"), "true");
    assert_eq!(exists(&mut m, "x.txt"), "false");
    run(&mut m, "set-current-directory \"..\"");
    assert_eq!(exists(&mut m, "x.txt"), "true");
    assert_eq!(exists(&mut m, "y.txt"), "false");
    run(&mut m, "file-open \"w.txt\" file-print \"w\" file-close");
    assert!(
        dir.join("sub")
            .join("sub2")
            .join("..")
            .join("w.txt")
            .is_file()
    );
    // An absolute folder is taken as it is.
    let top = dir.to_string_lossy().replace('\\', "/");
    run(&mut m, &format!("set-current-directory \"{top}\""));
    assert_eq!(exists(&mut m, "top.txt"), "true");
    assert!(m.run("set-current-directory 3").is_err());
}

// A value read from a file consumes the one delimiter after it (NetLogo 7.0.4, see `ext_files`), so
// the file has an empty line after `[3 4]` for the first `file-read-line` to read.
#[test]
fn values_are_read_from_strings_and_files() {
    let mut m = blank("globals [ a b c d r s t ]");
    assert_eq!(
        shown(
            &mut m,
            "read-from-string \"[1 -2.5e1 [\\\"a\\\" true] nobody]\""
        ),
        "[1 -25 [\"a\" true] nobody]"
    );
    assert!(m.report("read-from-string \"foo\"").is_err());
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("logos-file-read");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("map.txt"),
        "1 2.5\n\"text\" [3 4]\n\nlast line\r\n",
    )
    .unwrap();
    m.set_directory(&dir);
    assert_eq!(shown(&mut m, "file-exists? \"map.txt\""), "true");
    assert_eq!(shown(&mut m, "file-exists? \"none.txt\""), "false");
    run(
        &mut m,
        "file-open \"map.txt\"
         set a file-read set b file-read set c file-read set d file-read
         set r file-read-line set s file-read-line set t file-at-end?",
    );
    assert_eq!(
        shown(&mut m, "(list a b c d r s t)"),
        "[1 2.5 \"text\" [3 4] \"\" \"last line\" true]"
    );
    let err = m.run("set a file-read").unwrap_err().to_string();
    assert_eq!(err, "The end of file has been reached");
    run(&mut m, "file-close");
    assert!(m.run("set a file-read").is_err());
}

/// `at-points`: the agents on the patches at the offsets from the agent running it, point by
/// point, each patch once, wrapping around the world's edges.
#[test]
fn at_points_keeps_the_points_order() {
    let mut m = blank("to setup clear-all crt 1 [ setxy 0.4 0 ] ask patch 1 0 [ sprout 2 ] end");
    run(&mut m, "setup");
    let coords = match m
        .report("[patches at-points [[1 0] [0 1] [1 0] [-20 0]]] of turtle 0")
        .unwrap()
    {
        Value::AgentSet(logos_engine_native::AgentSet::PatchList(ids)) => ids
            .iter()
            .map(|p| m.world().topology().patch_coords(*p))
            .collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(coords, [(1, 0), (0, 1), (13, 0)]);
    assert_eq!(
        whos(&mut m, "[turtles at-points [[1 0] [0 0]]] of turtle 0"),
        [1, 2, 0]
    );
    assert_eq!(num(&mut m, "count patches at-points [[0 0] [2 2]]"), 2.0);
}

/// Where a recorded value and the engine's first differ, numbers compared bit for bit.
fn difference(recorded: &NlValue, engine: &NlValue, at: &str) -> Option<String> {
    match (recorded, engine) {
        (NlValue::Number(a), NlValue::Number(b)) if a.to_bits() == b.to_bits() => None,
        (NlValue::List(a), NlValue::List(b)) => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                if let Some(d) = difference(x, y, &format!("{at}[{i}]")) {
                    return Some(d);
                }
            }
            (a.len() != b.len()).then(|| format!("{at}: {} items, engine {}", a.len(), b.len()))
        }
        (a, b) if a == b && !matches!(a, NlValue::Number(_)) => None,
        (a, b) => Some(format!("{at}: recorded {a:?}, engine {b:?}")),
    }
}

/// Each sequence of `random.json` run as the NetLogo code it was recorded from: in a blank
/// model, `clear-all`, `random-seed <seed>`, then the commands, then `result`.
#[test]
fn the_recorded_random_sequences_run_as_code() {
    if common::without_recordings("the_recorded_random_sequences_run_as_code") {
        return;
    }
    with_big_stack(|| {
        let path = recordings().join("random.json");
        let text = std::fs::read_to_string(&path).unwrap();
        let file: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(
            !file["netlogo"]
                .as_str()
                .unwrap_or_default()
                .contains("mock"),
            "random.json was recorded with the mock bridge"
        );
        let mut matched = Vec::new();
        let mut failed = Vec::new();
        for s in file["sequences"].as_array().unwrap() {
            let name = s["name"].as_str().unwrap();
            let seed = s["seed"].as_i64().unwrap();
            let commands = s["commands"].as_str().unwrap();
            let label = format!("{name} (seed {seed})");
            let mut m = blank("globals [ result ]");
            let outcome = m
                .run(&format!("clear-all random-seed {seed}\n{commands}"))
                .map_err(|e| e.to_string())
                .and_then(|_| m.report("result").map_err(|e| e.to_string()));
            let recorded = NlValue::from_json(&s["value"]).unwrap();
            match outcome {
                Ok(v) => match difference(&recorded, &m.world().to_protocol(&v), "value") {
                    None => matched.push(label),
                    Some(d) => failed.push(format!("{label}: {d}")),
                },
                Err(e) => failed.push(format!("{label}: {e}")),
            }
        }
        println!("matched {}: {matched:?}", matched.len());
        assert!(
            failed.is_empty(),
            "differ from NetLogo:\n{}",
            failed.join("\n")
        );
    });
}

/// Two breeds may declare the same variable name (AA4-Combined's settlements and water points
/// both own `sarg`); code names it once and each breed uses its own.
#[test]
fn breeds_may_share_a_variable_name() {
    let mut m = blank(
        "breed [ as a ] breed [ bs b ] as-own [ tag ] bs-own [ tag ] globals [ out ]
         to go create-as 1 [ set tag 1 ] create-bs 1 [ set tag 2 ]
           set out sum [tag] of as + sum [tag] of bs * 10 end",
    );
    run(&mut m, "go");
    assert_eq!(num(&mut m, "out"), 21.0);
}

/// With `LOGOS_FIXED_CLOCK` unset (as it is in every normal run) `timer` is the real clock: it
/// moves by itself and `reset-timer` brings it back to 0.
#[test]
fn timer_is_real_when_the_test_clock_is_not_asked_for() {
    if std::env::var_os("LOGOS_FIXED_CLOCK").is_some() {
        return;
    }
    let mut m = blank("");
    run(&mut m, "reset-timer");
    std::thread::sleep(std::time::Duration::from_millis(60));
    let t = num(&mut m, "timer");
    assert!((0.06..5.0).contains(&t), "{t}");
    run(&mut m, "reset-timer");
    assert!(num(&mut m, "timer") < t);
}

/// `turtles-on neighbors` and `neighbors4` (counted from each neighbor without making the
/// agentset) count and find what adding up each neighbor's own turtles finds, for all turtles
/// and a breed; and `turtles-on` of a few turtles that share a patch counts that patch once.
#[test]
fn turtles_on_neighbors_counts_what_each_neighbor_holds() {
    let mut m = blank(
        "breed [ wolves wolf ]
         patches-own [ n-a n-b n-c n-d n-e n-f ]
         to setup
           clear-all
           random-seed 7
           crt 150 [ setxy random-xcor random-ycor ]
           create-wolves 60 [ setxy random-xcor random-ycor ]
         end",
    );
    run(&mut m, "setup");
    run(
        &mut m,
        "ask patches [
           set n-a count turtles-on neighbors
           set n-b sum [ count turtles-here ] of neighbors
           set n-c count wolves-on neighbors4
           set n-d sum [ count wolves-here ] of neighbors4
           set n-e ifelse-value any? wolves-on neighbors [ 1 ] [ 0 ]
           set n-f ifelse-value any? neighbors with [ any? wolves-here ] [ 1 ] [ 0 ]
         ]",
    );
    assert_eq!(
        num(
            &mut m,
            "count patches with [ n-a != n-b or n-c != n-d or n-e != n-f ]"
        ),
        0.0
    );
    assert!(num(&mut m, "sum [ n-a ] of patches") > 0.0);
    assert!(num(&mut m, "sum [ n-e ] of patches") > 0.0);
    // Four turtles on one patch: their patch is counted once.
    run(&mut m, "ask turtle 0 [ hatch 3 ]");
    assert_eq!(
        num(
            &mut m,
            "count turtles-on (turtle-set turtle 0 turtles with [ who > 209 ])"
        ),
        num(&mut m, "count turtles-on turtle 0")
    );
}

/// `shapes` lists "default" first, then the other turtle shapes in alphabetical order, whatever
/// the model file's order (NetLogo 7.0.4, measured as a black box on a model whose shapes are
/// stored as database, person, none, dot, x, default, and on Random Seed Example).
#[test]
fn shapes_list_default_first_then_the_rest_sorted() {
    let mut m = blank("");
    m.set_shapes(
        ["database", "person", "none", "dot", "x", "default"]
            .into_iter()
            .map(String::from),
    );
    assert_eq!(
        shown(&mut m, "shapes"),
        r#"["default" "database" "dot" "none" "person" "x"]"#
    );
    m.set_shapes(["bird 2", "bird", "airplane"].into_iter().map(String::from));
    assert_eq!(
        shown(&mut m, "shapes"),
        r#"["default" "airplane" "bird" "bird 2"]"#
    );
}

/// A model that changes the list `shapes` gave it changes its own copy: the next `shapes`
/// reports the model's shapes again.
#[test]
fn a_list_of_shapes_changed_leaves_the_shapes_alone() {
    let mut m = blank("");
    m.set_shapes(["bird", "airplane"].into_iter().map(String::from));
    for changed in [
        "replace-item 0 shapes \"x\"",
        "but-first shapes",
        "lput \"x\" shapes",
        "remove \"bird\" shapes",
        "sort-by [ [a b] -> a > b ] shapes",
    ] {
        let _ = shown(&mut m, changed);
        assert_eq!(
            shown(&mut m, "shapes"),
            r#"["default" "airplane" "bird"]"#,
            "after {changed}"
        );
    }
}

/// `link-shapes` lists "default" first, then the other link shapes in alphabetical order
/// (NetLogo 7.0.4, measured: link shapes stored as zeta, default, cut, alpha).
#[test]
fn link_shapes_list_default_first_then_the_rest_sorted() {
    let mut m = blank("");
    assert_eq!(shown(&mut m, "link-shapes"), r#"["default"]"#);
    m.set_link_shapes(
        ["zeta", "default", "cut", "alpha"]
            .into_iter()
            .map(String::from),
    );
    assert_eq!(
        shown(&mut m, "link-shapes"),
        r#"["default" "alpha" "cut" "zeta"]"#
    );
}

/// `clear-turtles` leaves no turtle on any patch, of a few turtles and of more than there are
/// patches, some of them dead; and `diffuse` of a color gives what it gives of any number.
#[test]
fn patches_after_clear_turtles_and_diffused_colors() {
    let mut m = blank(
        "patches-own [ level ]\n\
         to make [ n ] create-turtles n [ setxy random-xcor random-ycor ] ask n-of (n / 3) turtles [ die ] end",
    );
    for n in [0, 1, 9, 5000] {
        m.run(&format!("random-seed {n} make {n} clear-turtles"))
            .unwrap();
        let on = "(list count turtles sum [ count turtles-here ] of patches)";
        assert_eq!(shown(&mut m, on), "[0 0]", "after {n} turtles");
        m.run("create-turtles 1").unwrap();
        let who = "[ who ] of [ turtles-here ] of patch 0 0";
        assert_eq!(shown(&mut m, who), "[0]", "after {n} turtles");
    }
    m.run(
        "ask patches [ set level (pxcor * 7 + pycor * 3) mod 140 set pcolor level ] \
         repeat 5 [ diffuse level 0.7 diffuse pcolor 0.7 ]",
    )
    .unwrap();
    assert_eq!(shown(&mut m, "count patches with [ level != pcolor ]"), "0");
}

/// `count` of a set each patch keeps gives what counting the same patches one by one gives, for
/// every comparison, and when the variable holds something else.
#[test]
fn counts_of_a_kept_set_of_patches() {
    let mut m = blank(
        "patches-own [ near level other-level ]
         to setup
           ask patches [ set near patches in-radius 3 set level random 5 set other-level level ]
         end",
    );
    m.run("random-seed 3 setup").unwrap();
    for test in ["= 2", "!= 2", "< 2", "> 2", "<= 2", ">= 2"] {
        let differ = format!(
            "count patches with [ count near with [ level {test} ] !=              length filter [ p -> [ level ] of p {test} ] sort near ]"
        );
        assert_eq!(shown(&mut m, &differ), "0", "{test}");
    }
    let near = "[ count near with [ level = 2 ] ] of patch 0 0";
    let before = shown(&mut m, near);
    m.run("ask patch 0 0 [ set level \"two\" ] ask patch 9 9 [ set level \"two\" ]")
        .unwrap();
    let counted = "[ count near with [ level = other-level ] ] of patch 9 9";
    let all = shown(&mut m, "[ count near ] of patch 9 9 - 1");
    assert_eq!(shown(&mut m, counted), all);
    m.run("ask patch 0 0 [ set level other-level ]").unwrap();
    assert_eq!(shown(&mut m, near), before);
    m.run("ask patch 0 0 [ set near 5 ]").unwrap();
    assert!(m.report(near).is_err());
}

/// `n-of` all the turtles or patches picks the members, and leaves the random numbers, that it
/// does for a list of the same agents, with and without dead turtles among the living.
#[test]
fn n_of_all_the_agents_is_n_of_their_list() {
    let mut m = blank("");
    m.run("create-turtles 40").unwrap();
    for dead in [0, 7, 20] {
        m.run(&format!("random-seed 1 ask n-of {dead} turtles [ die ]"))
            .unwrap();
        for n in [0, 1, 2, 3, 10, 13] {
            for (all, some) in [
                ("turtles", "(turtles with [ who >= 0 ])"),
                ("patches", "(patches with [ pxcor < 1000 ])"),
            ] {
                for prim in ["n-of", "up-to-n-of"] {
                    let mut picked = |set: &str| {
                        m.run("random-seed 8").unwrap();
                        shown(
                            &mut m,
                            &format!("(list sort {prim} {n} {set} random 1000000)"),
                        )
                    };
                    assert_eq!(picked(all), picked(some), "{prim} {n} {all}, {dead} dead");
                }
            }
        }
    }
}

/// `uphill` and its kin give the same places, headings and draws compiled as from the tree, by
/// a variable that holds only numbers, one that also holds other values, and a patch's place.
#[cfg(feature = "jit")]
#[test]
fn climbing_compiled_is_climbing_from_the_tree() {
    const CODE: &str = "patches-own [ level mixed ]
        to go
          ask turtles [ uphill level downhill mixed ]
          ask turtles [ uphill4 pcolor downhill4 pycor uphill pxcor ]
        end
        to-report state
          report (list map [ t -> [ (list xcor ycor heading) ] of t ] sort turtles random 1000000)
        end";
    let states = |jit: bool| -> Vec<String> {
        let mut m = blank(CODE);
        m.set_jit(jit).unwrap();
        m.run(
            "random-seed 5 ask patches [ set level random 6 set pcolor random 140 \
             set mixed ifelse-value (random 4 = 0) [ \"none\" ] [ 0 - random 9 ] ] \
             create-turtles 60 [ setxy random-xcor random-ycor ] \
             ask turtle 3 [ create-link-with turtle 4 [ tie ] ] ask turtle 5 [ pen-down ]",
        )
        .unwrap();
        (0..60)
            .map(|_| {
                m.run("go").unwrap();
                shown(&mut m, "state")
            })
            .collect()
    };
    assert_eq!(states(true), states(false));

    let mut m = blank(CODE);
    m.run("ask patch 1 1 [ set level 5 ] create-turtles 1 [ uphill level ]")
        .unwrap();
    assert_eq!(
        shown(&mut m, "[ (list xcor ycor heading) ] of turtle 0"),
        "[1 1 45]"
    );
}

/// `length` of a `word` counts the characters of its text, compiled as from the tree: with other
/// such text inside, letters outside ASCII, lists, and an input that is an error.
#[cfg(feature = "jit")]
#[test]
fn length_of_a_word_is_the_length_of_its_text() {
    const CODE: &str = "globals [ short ]
        to-report inner [ n ] report length (word \"ab\" n) end
        to-report lengths report (list
          length (word) length (word 0.25 \"\" 3) length (word \"é\" \"日本\" inner 5 [ 1 \"a\" ])
          length word self short length (word nobody true turtles) length short
          length (word \"a\" length (word \"b\" inner 1234567)) (length (word label) = 4)) end
        to-report bad report length (word \"abc\" item (count turtles) [ 1 2 ]) end";
    let found = |jit: bool| -> Vec<String> {
        let mut m = blank(CODE);
        m.set_jit(jit).unwrap();
        m.run("create-turtles 3 [ set label 0.25 ] set short \"naïve\"")
            .unwrap();
        let mut found = Vec::new();
        for _ in 0..40 {
            found.push(shown(&mut m, "[ lengths ] of turtle 1"));
            found.push(match m.report("[ bad ] of turtle 1") {
                Ok(v) => format!("{v:?}"),
                Err(e) => e.to_string(),
            });
        }
        found
    };
    assert_eq!(found(true), found(false));
}
