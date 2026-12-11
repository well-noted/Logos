//! The speed shortcuts give what the general code gives: `one-of`
//! among the neighbors without making the agentset draws the same numbers and picks the same
//! patch; `count` and `any?` of turtles here or on something count without the agentset; and
//! the frames calls use again are never ones an anonymous procedure still holds. Each shortcut
//! applies only where the primitive is written in place, so the same code with the agentset in
//! a local variable runs the general way and is the reference.

mod common;

use common::{language, with_big_stack};
use logos_engine_native::{Interface, Model, Topology};

fn model(code: &str, wraps: bool) -> Model {
    let topology = Topology::new((-3, 3), (-2, 2), wraps, wraps).unwrap();
    Model::new(language(), &[code], &Interface::default(), topology, 0)
        .unwrap_or_else(|e| panic!("the code doesn't compile: {e}\n{code}"))
}

/// Two outcomes are the same, or both errors of one primitive that NetLogo words two ways: a
/// reporter typed as the observer is checked for the types of its inputs when it compiles
/// ("SUM expected this input to be a list, but got a string instead"), the same code in a
/// procedure fails when it runs ("SUM expected input to be a list but got the string ...").
fn same_error(compiled: &str, tree: &str) -> bool {
    compiled == tree
        || (tree.starts_with("error: ")
            && tree.contains(" expected this input to be ")
            && compiled.starts_with("error: ")
            && compiled.split(" expected").next() == tree.split(" expected").next())
}

fn shown(model: &mut Model, reporter: &str) -> String {
    match model.report(reporter) {
        Ok(v) => logos_engine_native::dump::dump(model.world(), &v, true),
        Err(e) => panic!("{reporter}: {e}"),
    }
}

fn run(model: &mut Model, commands: &str) {
    model
        .run(commands)
        .unwrap_or_else(|e| panic!("{commands}: {e}"));
}

const NEIGHBORS: &str = "
    to-report fast
      report (list one-of neighbors4 one-of neighbors random 1000)
    end
    to-report slow
      let n4 neighbors4
      let n8 neighbors
      report (list one-of n4 one-of n8 random 1000)
    end
    to-report each-patch [ way ]
      random-seed 7
      report map [ p -> [ runresult way ] of p ] sort patches
    end
    to-report from-turtles [ way ]
      random-seed 8
      report map [ t -> [ runresult way ] of t ] sort turtles
    end";

#[test]
fn one_of_the_neighbors_picks_and_draws_as_the_agentset_does() {
    with_big_stack(|| {
        for wraps in [true, false] {
            let mut m = model(NEIGHBORS, wraps);
            run(&mut m, "crt 20 [ setxy random-xcor random-ycor ]");
            for reporter in ["each-patch", "from-turtles"] {
                let fast = shown(&mut m, &format!("{reporter} [ -> fast ]"));
                let slow = shown(&mut m, &format!("{reporter} [ -> slow ]"));
                assert_eq!(fast, slow, "{reporter}, wrapping {wraps}");
            }
            // The observer has no neighbors.
            let err = m.report("one-of neighbors4").unwrap_err().to_string();
            let general = m.report("[ one-of neighbors4 ] of nobody");
            assert!(err.contains("NEIGHBORS4"), "{err}");
            assert!(general.is_err());
        }
    });
}

const HERE: &str = "
    breed [ cans can ]
    to setup
      clear-all
      create-cans 25 [ setxy random-pxcor random-pycor ]
      create-turtles 25 [ setxy random-pxcor random-pycor ]
      ask n-of 8 cans [ die ]
    end
    to-report fast
      report (list count turtles-here count cans-here any? cans-here any? turtles-here
                   count cans-on neighbors any? cans-on neighbors4 count turtles-on self
                   any? cans-on one-of patches)
    end
    to-report slow
      let th turtles-here
      let ch cans-here
      let cn cans-on neighbors
      let c4 cans-on neighbors4
      let ts turtles-on self
      let somewhere cans-on one-of patches
      report (list count th count ch any? ch any? th count cn any? c4 count ts any? somewhere)
    end
    to-report each-patch [ way ]
      random-seed 9
      report map [ p -> [ runresult way ] of p ] sort patches
    end
    to-report each-turtle [ way ]
      random-seed 9
      report map [ t -> [ runresult way ] of t ] sort turtles
    end";

#[test]
fn counting_turtles_here_and_on_gives_what_the_agentset_gives() {
    with_big_stack(|| {
        for wraps in [true, false] {
            let mut m = model(HERE, wraps);
            run(&mut m, "random-seed 3 setup");
            for reporter in ["each-patch", "each-turtle"] {
                let fast = shown(&mut m, &format!("{reporter} [ -> fast ]"));
                let slow = shown(&mut m, &format!("{reporter} [ -> slow ]"));
                assert_eq!(fast, slow, "{reporter}, wrapping {wraps}");
            }
            // Breeds and lists of turtles are counted without listing them, dead ones left out.
            assert_eq!(shown(&mut m, "count cans"), "17");
            assert_eq!(shown(&mut m, "length [ self ] of cans"), "17");
            run(&mut m, "ask n-of 5 cans [ die ]");
            assert_eq!(shown(&mut m, "count cans"), "12");
            let err = m.report("count turtles-here").unwrap_err().to_string();
            assert!(err.contains("TURTLES-HERE"), "{err}");
        }
    });
}

#[test]
fn frames_used_again_are_never_held_by_an_anonymous_procedure() {
    with_big_stack(|| {
        let mut m = model(
            "globals [ g ]
             to-report adder [ n ] report [ x -> x + n ] end
             to-report square [ x ] let y x * x report y end
             to-report box
               let v 0
               report (list [ -> v ] [ x -> set v x ])
             end
             to keep [ n ] set g lput [ -> n * 10 ] g end
             to-report two-adders
               let a adder 1
               let s square 3
               let b adder 10
               report (list (runresult a 5) s (runresult b 5))
             end
             to-report boxed
               let b box
               (run item 1 b 42)
               let s square 2
               report runresult item 0 b
             end",
            true,
        );
        // Two closures from two calls of one procedure, with calls between them.
        assert_eq!(
            shown(
                &mut m,
                "(list (runresult (adder 1) 5) (square 7) (runresult (adder 10) 5))"
            ),
            "[6 49 15]"
        );
        assert_eq!(shown(&mut m, "two-adders"), "[6 9 15]");
        // A closure keeps the frame of the call that made it, and the variable it sets.
        assert_eq!(shown(&mut m, "boxed"), "42");
        // The inputs of an anonymous command's calls, kept by closures made in them.
        run(
            &mut m,
            "set g [] foreach [1 2 3] [ i -> keep i ] (foreach [4 5] [ i -> keep i ])",
        );
        assert_eq!(
            shown(&mut m, "map [ f -> runresult f ] g"),
            "[10 20 30 40 50]"
        );
        assert_eq!(
            shown(
                &mut m,
                "map [ f -> runresult f ] map [ i -> [ -> i ] ] [7 8 9]"
            ),
            "[7 8 9]"
        );
        // Text run with the caller's variables, many times over.
        run(
            &mut m,
            "set g 0 repeat 50 [ let x 3 run \"set g g + x\" ] repeat 10 [ set g g + runresult \"g * 0 + 1\" ]",
        );
        assert_eq!(shown(&mut m, "g"), "160");
    });
}

#[test]
fn breeds_compare_by_their_members() {
    with_big_stack(|| {
        let mut m = model(
            "breed [ frogs frog ] breed [ snakes snake ] breed [ newts newt ]
             undirected-link-breed [ vines vine ]",
            true,
        );
        // Two empty breeds have the same members, none; so do all turtles and an empty breed
        // when there are no turtles.
        assert_eq!(
            shown(
                &mut m,
                "(list (frogs = snakes) (turtles = frogs) (links = vines))"
            ),
            "[true true true]"
        );
        run(&mut m, "create-frogs 3 create-snakes 3");
        assert_eq!(
            shown(
                &mut m,
                "(list (frogs = snakes) (frogs = newts) (newts = vines) (turtles = frogs))"
            ),
            "[false false false false]"
        );
        assert_eq!(shown(&mut m, "count turtles with [ breed = frogs ]"), "3");
        run(&mut m, "ask snakes [ die ]");
        assert_eq!(
            shown(
                &mut m,
                "(list (turtles = frogs) (frogs = turtles) (snakes = newts))"
            ),
            "[true true true]"
        );
        assert_eq!(
            shown(&mut m, "frogs = turtle-set [ self ] of frogs"),
            "true"
        );
    });
}

/// Conditions of `with`, `all?` and `one-of ... with`, each also written as a reporter
/// procedure, which the shortcut leaves to the evaluator.
const CONDITIONS: &[&str] = &[
    "pcolor = red",
    "red = pcolor",
    "pcolor != red",
    "v > 3",
    "3 <= v",
    "v < g",
    "pcolor = red and v > 3",
    "pcolor = red or not (v >= 5)",
    "not flag",
    "flag",
    "flag and v = 2",
    "count turtles-here > 0",
    "v * 2 = g + 2",
    "[ v ] of patch 0 0 < v",
    "pcolor = [ pcolor ] of patch 0 0 and v != g",
];

#[test]
fn conditions_give_what_the_evaluator_gives() {
    with_big_stack(|| {
        let reporters: String = CONDITIONS
            .iter()
            .enumerate()
            .map(|(i, c)| format!("to-report c{i} report {c} end\n"))
            .collect();
        let code = format!(
            "globals [ g ] patches-own [ v flag ] turtles-own [ w ]
             to setup
               clear-all
               set g 4
               ask patches [ set pcolor one-of [ red green ] set v random 8 set flag v > 2 ]
               crt 10 [ setxy random-xcor random-ycor ]
             end
             {reporters}"
        );
        let mut m = model(&code, false);
        run(&mut m, "random-seed 11 setup");
        for (i, c) in CONDITIONS.iter().enumerate() {
            for (fast, slow) in [
                (
                    format!("count patches with [ {c} ]"),
                    format!("count patches with [ c{i} ]"),
                ),
                (
                    format!("all? patches [ {c} ]"),
                    format!("all? patches [ c{i} ]"),
                ),
                (
                    format!("[ count neighbors4 with [ {c} ] ] of patch 0 0"),
                    format!("[ count neighbors4 with [ c{i} ] ] of patch 0 0"),
                ),
                (
                    format!("random-seed 5 report one-of patches with [ {c} ]"),
                    format!("random-seed 5 report one-of patches with [ c{i} ]"),
                ),
            ] {
                let (fast, slow) = if fast.starts_with("random-seed") {
                    let f = fast.trim_start_matches("random-seed 5 report ").to_owned();
                    let s = slow.trim_start_matches("random-seed 5 report ").to_owned();
                    run(&mut m, "random-seed 5");
                    let a = shown(&mut m, &f);
                    run(&mut m, "random-seed 5");
                    let b = shown(&mut m, &s);
                    (a, b)
                } else {
                    (shown(&mut m, &fast), shown(&mut m, &slow))
                };
                assert_eq!(fast, slow, "{c}");
            }
        }
        // The same errors, in the same words.
        for c in [
            "v",
            "not v",
            "v and flag",
            "flag or v",
            "v < \"a\"",
            "pcolor = red and v",
        ] {
            let fast = m
                .report(&format!("count patches with [ {c} ]"))
                .unwrap_err();
            let code_err = m
                .report(&format!("count patches with [ runresult [ -> {c} ] ]"))
                .unwrap_err();
            assert_eq!(fast.to_string(), code_err.to_string(), "{c}");
        }
    });
}

#[test]
fn breed_counts_follow_births_deaths_and_breed_changes() {
    with_big_stack(|| {
        let mut m = model(
            "breed [ wolves wolf ] breed [ sheep a-sheep ]
             to-report counts
               report (list count wolves count sheep count turtles
                            length [ self ] of wolves length [ self ] of sheep)
             end",
            true,
        );
        let check = |m: &mut Model, expected: &str| {
            assert_eq!(shown(m, "counts"), expected);
        };
        check(&mut m, "[0 0 0 0 0]");
        run(&mut m, "create-wolves 5 create-sheep 7 crt 2");
        check(&mut m, "[5 7 14 5 7]");
        run(
            &mut m,
            "ask n-of 2 wolves [ die ] ask one-of sheep [ set breed wolves ]",
        );
        check(&mut m, "[4 6 12 4 6]");
        run(
            &mut m,
            "ask one-of wolves [ hatch-sheep 3 ] ask turtles with [ breed = turtles ] [ set breed sheep ]",
        );
        check(&mut m, "[4 11 15 4 11]");
        // Many deaths, so the turtles' columns are packed, then more births.
        run(&mut m, "create-sheep 100 ask sheep [ die ] create-wolves 3");
        check(&mut m, "[7 0 7 7 0]");
        run(&mut m, "clear-turtles create-sheep 2");
        check(&mut m, "[0 2 2 0 2]");
        run(&mut m, "clear-all");
        check(&mut m, "[0 0 0 0 0]");
    });
}

#[test]
fn a_small_breed_is_listed_in_the_order_of_all_turtles() {
    with_big_stack(|| {
        let mut m = model(
            "breed [ nodes node ] breed [ grains grain ] patches-own [ v ]
             to-report by-breed [ seed ]
               random-seed seed
               report [ who ] of nodes
             end
             to-report by-condition [ seed ]
               random-seed seed
               report [ who ] of turtles with [ breed = nodes ]
             end",
            true,
        );
        // Few nodes among many grains, then deaths, and turtles changing breed back and forth.
        run(
            &mut m,
            "create-grains 300 create-nodes 5 create-grains 300 create-nodes 4
             ask n-of 2 nodes [ die ] ask n-of 3 grains [ set breed nodes ]
             ask n-of 2 nodes [ set breed grains ] ask n-of 2 grains [ set breed nodes ]
             ask n-of 250 grains [ die ] create-nodes 2",
        );
        for seed in [1, 2, 3] {
            assert_eq!(
                shown(&mut m, &format!("by-breed {seed}")),
                shown(&mut m, &format!("by-condition {seed}"))
            );
        }
        assert_eq!(
            shown(&mut m, "count nodes"),
            shown(&mut m, "count turtles with [ breed = nodes ]")
        );
        // Counting with a condition counts what the agentset would hold.
        run(&mut m, "ask patches [ set v random 5 ]");
        for c in ["v > 2", "v = 1 or v = 4", "count turtles-here > 0"] {
            for set in ["patches", "[ neighbors ] of patch 0 0", "turtles"] {
                let c = if set == "turtles" { "who mod 3 = 0" } else { c };
                assert_eq!(
                    shown(&mut m, &format!("count ({set}) with [ {c} ]")),
                    shown(&mut m, &format!("length sort ({set}) with [ {c} ]")),
                    "{set} {c}"
                );
            }
        }
    });
}

#[test]
fn a_variable_takes_other_values_after_numbers_and_keeps_the_rest() {
    with_big_stack(|| {
        let mut m = model(
            "patches-own [ v ] turtles-own [ t ]
             to-report vs report map [ p -> [ v ] of p ] sort patches end
             to-report ts report map [ x -> [ t ] of x ] sort turtles end",
            true,
        );
        run(&mut m, "ask patches [ set v pxcor * 10 + pycor ]");
        let before = shown(&mut m, "vs");
        run(
            &mut m,
            "ask patch 0 0 [ set v \"a\" ] ask patch 1 1 [ set pcolor [ 255 0 0 ] ]",
        );
        let after = shown(&mut m, "vs");
        assert_eq!(
            after,
            before.replacen(" 0 ", " \"a\" ", 1),
            "{before}\n{after}"
        );
        assert_eq!(shown(&mut m, "[ pcolor ] of patch 1 1"), "[255 0 0]");
        assert_eq!(shown(&mut m, "[ pcolor ] of patch 2 1"), "0");
        // Turtles: a list in one, then births by hatching, deaths that pack the columns, and a
        // number again where the list was.
        run(
            &mut m,
            "crt 3 [ set t who ] ask turtle 1 [ set t [ 1 2 ] hatch 1 ]",
        );
        assert_eq!(shown(&mut m, "ts"), "[0 [1 2] 2 [1 2]]");
        run(
            &mut m,
            "crt 100 [ set t 7 ] ask turtles with [ t = 7 ] [ die ] ask turtle 3 [ set t 3 ]",
        );
        assert_eq!(shown(&mut m, "ts"), "[0 [1 2] 2 3]");
        run(&mut m, "clear-all crt 2 [ set t who + 0.5 ]");
        assert_eq!(shown(&mut m, "ts"), "[0.5 1.5]");
        assert_eq!(shown(&mut m, "[ v ] of patch 0 0"), "0");
    });
}

#[test]
fn comparisons_of_variables_read_as_numbers_give_what_the_evaluator_gives() {
    with_big_stack(|| {
        let mut m = model(
            "globals [ g ] patches-own [ v ] turtles-own [ w ] links-own [ k ]
             to setup
               clear-all
               set g 3
               ask patches [ set v random 6 ]
               ask patch 0 0 [ set v \"a\" ]
               ask patch 1 0 [ set v [ 1 2 ] ]
               crt 12 [ setxy random-xcor random-ycor set w random 4 set color one-of [ red 15 blue ] ]
               ask turtle 2 [ set w \"b\" ]
               ask turtles [ create-links-with other turtles with [ who < 3 ] ]
               ask links [ set k random 3 ]
             end",
            true,
        );
        run(&mut m, "random-seed 3 setup");
        let cases = [
            ("patches", "v = 3"),
            ("patches", "v != 3"),
            ("patches", "3 = v"),
            ("patches", "v = \"a\""),
            ("patches", "v != [ 1 2 ]"),
            ("patches", "v = g"),
            ("patches", "pxcor = pycor"),
            ("patches", "pxcor >= pycor"),
            ("patches", "pcolor = 0"),
            ("turtles", "w = 2"),
            ("turtles", "w != 2"),
            ("turtles", "w = \"b\""),
            ("turtles", "color = red"),
            ("turtles", "heading > 180"),
            ("turtles", "xcor < ycor"),
            ("turtles", "who <= 4"),
            ("turtles", "size = 1"),
            ("turtles", "pen-size >= 1"),
            ("turtles", "pxcor = 0"),
            ("turtles", "pcolor != 0"),
            ("turtles", "v = 3"),
            ("turtles", "v = \"a\""),
            ("links", "k = 1"),
            ("links", "color = 0"),
            ("links", "k < g"),
        ];
        for (set, c) in cases {
            let fast = shown(&mut m, &format!("count {set} with [ {c} ]"));
            let slow = shown(
                &mut m,
                &format!("count {set} with [ runresult [ -> {c} ] ]"),
            );
            assert_eq!(fast, slow, "{set}: {c}");
        }
        // Ordering a number against anything else fails the same way.
        for (set, c) in [("patches", "v < 3"), ("turtles", "w >= 1")] {
            let fast = m.report(&format!("count {set} with [ {c} ]")).unwrap_err();
            let slow = m
                .report(&format!("count {set} with [ runresult [ -> {c} ] ]"))
                .unwrap_err();
            assert_eq!(fast.to_string(), slow.to_string(), "{set}: {c}");
        }
    });
}

#[test]
fn primitives_left_to_the_tree_take_compiled_inputs_and_locals() {
    with_big_stack(|| {
        let mut m = model(
            "globals [ g ] patches-own [ v ]
             to-report f [ a b ]
               let c a + b
               let xs (list a b c)
               report (list item 1 xs word a b max xs remainder c 3 precision (c / 7) 2
                 length (sentence xs xs) [ pxcor ] of patch a 0 position c xs)
             end
             to-report counted [ n ]
               let k n * 2
               report (list count patches with [ pxcor = n ] count (patches with [ v > k ])
                 [ count neighbors with [ v = k ] ] of patch 0 0 count turtles-on patch n 0)
             end
             to-report errs [ a ]
               let xs [ 1 2 ]
               report item a xs
             end",
            false,
        );
        run(
            &mut m,
            "ask patches [ set v pxcor + pycor ] crt 3 [ setxy 1 0 ] set g 2",
        );
        assert_eq!(shown(&mut m, "f 1 2"), "[2 \"12\" 3 0 0.43 6 1 2]");
        assert_eq!(
            shown(&mut m, "f -2 2.5"),
            "[2.5 \"-22.5\" 2.5 0.5 0.07 6 -2 2]"
        );
        assert_eq!(shown(&mut m, "counted 1"), "[5 6 1 3]");
        assert_eq!(shown(&mut m, "counted 0"), "[5 15 2 0]");
        let err = m.report("errs 5").unwrap_err().to_string();
        let tree = m
            .report("runresult [ -> item 5 [ 1 2 ] ]")
            .unwrap_err()
            .to_string();
        assert_eq!(err, tree);
    });
}

#[test]
fn blocks_the_tree_runs_are_compiled_with_their_locals() {
    with_big_stack(|| {
        let mut m = model(
            "globals [ g ] turtles-own [ w ]
             to go-made [ n ]
               clear-turtles
               let k n * 2
               let total 0
               crt n [ set w k set total total + 1 ]
               ask turtle 0 [ hatch 2 [ set w w + k ] ]
               ask patch 0 0 [ sprout 1 [ set w k * 10 ] ]
               carefully [ set total total + 100 error \"no\" ] [ set total total + 1000 ]
               with-local-randomness [ set total total + 5 ]
               set g (list total sort [ w ] of turtles)
               let i 0
               loop [ set i i + 1 if i >= k [ set g lput i g stop ] ]
             end
             to concurrent
               let k 3
               clear-turtles
               crt 2 [ set w 0 ]
               ask-concurrent turtles [ repeat k [ set w w + 1 ] ]
               set g sort [ w ] of turtles
             end",
            false,
        );
        run(&mut m, "go-made 2");
        assert_eq!(shown(&mut m, "g"), "[1107 [4 4 8 8 40] 4]");
        run(&mut m, "go-made 1");
        assert_eq!(shown(&mut m, "g"), "[1106 [2 4 4 20] 2]");
        run(&mut m, "concurrent");
        assert_eq!(shown(&mut m, "g"), "[3 3]");
    });
}

#[test]
fn counting_the_neighbors_gives_what_the_agentset_gives() {
    with_big_stack(|| {
        for wraps in [true, false] {
            let mut m = model(
                "to-report fast report (list count neighbors count neighbors4 any? neighbors any? neighbors4) end
                 to-report slow
                   let n8 neighbors
                   let n4 neighbors4
                   report (list count n8 count n4 any? n8 any? n4)
                 end",
                wraps,
            );
            let fast = shown(&mut m, "map [ p -> [ fast ] of p ] sort patches");
            let slow = shown(&mut m, "map [ p -> [ slow ] of p ] sort patches");
            assert_eq!(fast, slow, "wrapping {wraps}");
            run(&mut m, "crt 3 [ setxy random-xcor random-ycor ]");
            let fast = shown(&mut m, "map [ t -> [ fast ] of t ] sort turtles");
            let slow = shown(&mut m, "map [ t -> [ slow ] of t ] sort turtles");
            assert_eq!(fast, slow, "turtles, wrapping {wraps}");
            let err = m.report("count neighbors").unwrap_err().to_string();
            let tree = m
                .report("count runresult [ -> neighbors ]")
                .unwrap_err()
                .to_string();
            // The observer's own command is refused when it compiles, in the words with a
            // slash; an anonymous procedure is refused when it is run, before it runs
            // anything, in the words NetLogo 7.0.4 has for that (recorded).
            assert_eq!(
                err,
                "You can't use NEIGHBORS in an observer context, because NEIGHBORS is turtle/patch-only."
            );
            assert_eq!(tree, "this code can't be run by the observer");
        }
    });
}

const NEIGHBORS_WITH: &str = "
    patches-own [ v w ]
    to setup
      clear-all
      ask patches [ set v random 10 set w v ]
      ask one-of patches [ set w \"none\" ]
    end
    to-report fast
      report (list count neighbors with [ v > 4 ] count neighbors4 with [ v < random 10 ]
                   neighbors with [ v > random 10 ] neighbors4 with [ v = 3 ]
                   any? neighbors with [ v > 8 ] any? neighbors4 with [ v < random 3 ]
                   other neighbors with [ v > 2 ] sum [ v ] of neighbors sum [ v ] of neighbors4
                   one-of neighbors random 1000)
    end
    to-report slow
      let n8 neighbors
      let n4 neighbors4
      report (list count n8 with [ v > 4 ] count n4 with [ v < random 10 ]
                   n8 with [ v > random 10 ] n4 with [ v = 3 ]
                   any? n8 with [ v > 8 ] any? n4 with [ v < random 3 ]
                   other n8 with [ v > 2 ] add-up n8 add-up n4
                   one-of n8 random 1000)
    end
    ; `of` a set shuffles it, which `sum [ v ] of neighbors` doesn't, so the reference adds the
    ; neighbors' numbers without `of` a set.
    to-report add-up [ s ]
      report sum map [ p -> [ v ] of p ] sort s
    end
    to-report each-patch [ way ]
      random-seed 11
      report map [ p -> [ runresult way ] of p ] sort patches
    end
    to-report each-turtle [ way ]
      random-seed 12
      report map [ t -> [ runresult way ] of t ] sort turtles
    end
    to-report sum-w
      report [ sum [ w ] of neighbors ] of patch 0 0
    end
    to-report observer-count report count neighbors with [ v > 1 ] end
    to-report observer-with report neighbors4 with [ v > 1 ] end";

#[test]
fn walking_the_neighbors_gives_what_the_agentset_gives() {
    with_big_stack(|| {
        for wraps in [true, false] {
            let mut m = model(NEIGHBORS_WITH, wraps);
            run(
                &mut m,
                "random-seed 4 setup crt 10 [ setxy random-xcor random-ycor ]",
            );
            for reporter in ["each-patch", "each-turtle"] {
                let fast = shown(&mut m, &format!("{reporter} [ -> fast ]"));
                let slow = shown(&mut m, &format!("{reporter} [ -> slow ]"));
                assert_eq!(fast, slow, "{reporter}, wrapping {wraps}");
            }
            // A neighbor whose variable isn't a number: the sum's error, as typed text, which
            // runs on the tree, gives it.
            run(&mut m, "ask patch 0 0 [ ask neighbors [ set w \"none\" ] ]");
            let fast = m.report("sum-w").unwrap_err().to_string();
            let tree = m.report("[ sum [ w ] of neighbors ] of patch 0 0");
            assert_eq!(fast, tree.unwrap_err().to_string(), "wrapping {wraps}");
            for observer in ["observer-count", "observer-with"] {
                let err = m.report(observer).unwrap_err().to_string();
                assert!(err.contains("NEIGHBORS"), "{observer}: {err}");
            }
        }
    });
}

/// The list primitives and `map` compiled, each given what the tree is given, as typed text
/// (which runs on the tree): the same results, and the same errors.
#[test]
fn compiled_list_primitives_give_what_the_tree_gives() {
    let cases = [
        "(list first l last l but-first l but-last l item 2 l sublist l 1 4 length l sum l)",
        "(list first t last t but-first t but-last t item 30 t sublist t 3 38 length t sum t)",
        "(list first s last s but-first s but-last s item 1 s sublist s 1 2 length s)",
        "(list fput 0 l lput 0 l replace-item 1 l 9 remove-item 1 l sentence l l)",
        "(list item 2.7 l sublist l 1.5 3.9 but-first [ 1 ] sum [])",
        "(map [ [ a b ] -> a * b ] l l)",
        "map [ x -> x + 1 ] but-first t",
        "map [ x -> x ] []",
        "first filter [ x -> false ] l",
        "last filter [ x -> false ] l",
        "but-first filter [ x -> false ] l",
        "item 9 l",
        "item -1 l",
        "sublist l 3 2",
        "sublist l 0 99",
        "sublist l -1 2",
        "first (substring s 0 0)",
        "sum s",
        "item 0 (first l)",
        "(map [ [ a b ] -> a + b ] l t)",
        "map [ [ a b ] -> a + b ] l",
        "map [ x -> x * 2 ] (first l)",
        "map [ x -> first x ] (list [ 1 ] [] )",
    ];
    let procedures: String = cases
        .iter()
        .enumerate()
        .map(|(i, c)| format!("to-report case{i} report {c} end\n"))
        .collect();
    let code = format!(
        "globals [ l t s ]
         to setup
           set l [ 1 2 3 \"a\" 5 6 ]
           set t fput 0 n-values 40 [ i -> i * 2 ]
           set s \"logos\"
         end
         to-report plus [ k ] report map [ x -> x + k ] t end
         {procedures}"
    );
    with_big_stack(move || {
        let mut m = model(&code, true);
        run(&mut m, "setup");
        let outcome = |m: &mut Model, text: &str| match m.report(text) {
            Ok(v) => logos_engine_native::dump::dump(m.world(), &v, true),
            Err(e) => format!("error: {e}"),
        };
        for (i, c) in cases.iter().enumerate() {
            let compiled = outcome(&mut m, &format!("case{i}"));
            let tree = outcome(&mut m, c);
            assert!(same_error(&compiled, &tree), "{c}: {compiled} / {tree}");
        }
        // An anonymous procedure that reads the code's own input.
        let compiled = outcome(&mut m, "plus 5");
        let tree = outcome(&mut m, "map [ x -> x + 5 ] t");
        assert_eq!(compiled, tree);
    });
}

/// The parts of a `with` condition that are the same for every member (`[ pxcor ] of myself`)
/// kept for the walk give what the tree gives, which works them out for each member: numbers
/// and other values, an error only where the tree reaches the part, and walks inside walks,
/// each with its own `myself`.
#[test]
fn parts_kept_for_a_walk_give_what_the_tree_gives() {
    let cases = [
        "map [ a -> [ count patches with [ pxcor = [ pxcor ] of myself or v = [ t ] of myself - 1 ] ] of a ] sort turtles",
        "map [ a -> [ count patches with [ plabel = [ label ] of myself ] ] of a ] sort turtles",
        "map [ a -> [ sort patches with [ v > [ t ] of myself and pycor <= [ pycor ] of myself ] ] of a ] sort turtles",
        "sort [ who ] of turtles with [ count patches with [ pxcor = [ pxcor ] of myself ] > 4 ]",
        "count patches with [ v > 9 and pxcor = [ pxcor ] of myself ]",
        "count patches with [ pxcor = [ pxcor ] of myself ]",
        "map [ a -> [ count patches with [ v = [ label ] of myself ] ] of a ] sort turtles",
        "map [ a -> [ sort [ who ] of turtles with [ distance myself <= 3 and self != myself ] ] of a ] sort turtles",
        "map [ a -> [ count patches with [ distance myself < 2.5 ] ] of a ] sort turtles",
        "map [ a -> [ (list distance turtle 0 distancexy 1 -1 distance patch 2 1) ] of a ] sort turtles",
        "count turtles with [ distance myself < 2 ]",
        "[ distance nobody ] of turtle 1",
        "[ distancexy (item 0 (list \"a\")) 1 ] of turtle 1",
        "distance turtle 0",
        "map [ a -> [ (list patch-at 1 -1 patch-at 20 0 [ v ] of patch-at -1 0) ] of a ] sort turtles",
        "map [ p -> [ patch-at 3 2.6 ] of p ] sort patches",
        "patch-at 1 1",
        "map [ p -> [ plabel = \"x\" ] of p ] sort patches",
        "map [ p -> [ \"x\" != plabel ] of p ] sort patches",
        "map [ p -> [ pcolor = \"x\" ] of p ] sort patches",
        "map [ a -> [ label = \"x\" ] of a ] sort turtles",
        "map [ a -> [ (ifelse-value label != \"y\" [ 1 ] [ 0 ]) ] of a ] sort turtles",
        "map [ k -> count patches with [ v = k ] ] [ 0 1 2 3 4 ]",
        "map [ k -> sort patches with [ v < k - 1 ] ] [ 2 3 ]",
        "map [ k -> count patches with [ v = k ] ] [ \"a\" 2 ]",
        "map [ k -> [ count neighbors with [ v >= k ] ] of patch 0 0 ] [ 1 3 ]",
        "count patches with [ pxcor = max-pxcor - 1 ]",
        "count patches with [ v > max-pxcor / (max-pxcor - max-pxcor) ]",
        "map [ k -> count turtles with [ t != k ] ] [ 1 2 ]",
        "[ patch-at (item 0 (list \"a\")) 0 ] of turtle 0",
    ];
    let procedures: String = cases
        .iter()
        .enumerate()
        .map(|(i, c)| format!("to-report case{i} report {c} end\n"))
        .collect();
    let code = format!(
        "patches-own [ v ]
         turtles-own [ t ]
         to setup
           clear-all
           ask patches [ set v random 5 if random 3 = 0 [ set plabel \"x\" ] ]
           crt 6 [ setxy random-xcor random-ycor set t random 5 set label one-of [ \"x\" \"y\" 3 ] ]
         end
         {procedures}"
    );
    with_big_stack(move || {
        for wraps in [true, false] {
            let mut m = model(&code, wraps);
            run(&mut m, "random-seed 5 setup");
            let outcome = |m: &mut Model, text: &str| match m.report(text) {
                Ok(v) => logos_engine_native::dump::dump(m.world(), &v, true),
                Err(e) => format!("error: {e}"),
            };
            for (i, c) in cases.iter().enumerate() {
                let compiled = outcome(&mut m, &format!("case{i}"));
                let tree = outcome(&mut m, c);
                // A reporter typed as the observer is refused when it compiles, in NetLogo's words
                // ("turtle/patch-only"); the procedure's runtime error says "or".
                assert!(
                    same_error(
                        &compiled.replace("turtle or patch", "turtle/patch"),
                        &tree.replace("turtle or patch", "turtle/patch")
                    ),
                    "{c}, wrapping {wraps}: {compiled} / {tree}"
                );
            }
        }
    });
}

/// An `ask` passes over a member that one before it killed: the walk fetches each member
/// before the one before it runs, so its turn looks for it again. Compiled procedures and
/// typed text (which runs on the tree) give the same.
#[test]
fn an_ask_passes_over_members_killed_before_their_turn() {
    let code = "
        turtles-own [ t ]
        globals [ ran ]
        to kill-rest
          set ran 0
          ask turtles [ ask other turtles [ die ] set t t + 1 set ran ran + 1 ]
        end
        to kill-next
          set ran 0
          ask turtles [ ask turtles with [ who = [ who ] of myself + 1 ] [ die ] set t t + 1 set ran ran + 1 ]
        end
        to kill-some
          set ran 0
          ask turtles [ if random 2 = 0 [ ask one-of other turtles [ die ] ] set t t + 1 set ran ran + 1 ]
        end";
    with_big_stack(move || {
        let mut m = model(code, true);
        run(&mut m, "crt 20 kill-rest");
        assert_eq!(shown(&mut m, "(list ran count turtles)"), "[1 1]");
        let tree = |name: &str| match name {
            "kill-next" => {
                "set ran 0 ask turtles [ ask turtles with [ who = [ who ] of myself + 1 ] [ die ] set t t + 1 set ran ran + 1 ]"
            }
            _ => {
                "set ran 0 ask turtles [ if random 2 = 0 [ ask one-of other turtles [ die ] ] set t t + 1 set ran ran + 1 ]"
            }
        };
        for name in ["kill-next", "kill-some"] {
            run(&mut m, &format!("clear-all random-seed 3 crt 30 {name}"));
            let compiled = shown(&mut m, "(list ran sort [ who ] of turtles)");
            run(
                &mut m,
                &format!("clear-all random-seed 3 crt 30 {}", tree(name)),
            );
            let typed = shown(&mut m, "(list ran sort [ who ] of turtles)");
            assert_eq!(compiled, typed, "{name}");
        }
    });
}

/// What each part of an `ask` costs per member (run by hand, closures on or off:
/// `cargo test --release --test speed ask_costs -- --ignored --nocapture`).
#[test]
#[ignore]
fn ask_costs() {
    with_big_stack(|| {
        let cases = [
            ("patches", ""),
            ("patches", "set g 1"),
            ("patches", "let x v"),
            ("patches", "set v 1"),
            ("patches", "set v v"),
            ("patches", "set pcolor pcolor"),
            ("patches", "set g count neighbors"),
            ("turtles", ""),
            ("turtles", "let x t"),
            ("turtles", "set t 1"),
            ("turtles", "set t t"),
            ("turtles", "set heading heading"),
        ];
        let rounds = 400;
        // In procedures, which run compiled when closures are on; typed text runs on the tree.
        let procedures: String = cases
            .iter()
            .enumerate()
            .map(|(i, (set, body))| {
                format!("to go-{i} repeat {rounds} [ ask {set} [ {body} ] ] end\n")
            })
            .collect();
        let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
        let mut m = Model::new(
            language(),
            &[&format!(
                "globals [ g ] patches-own [ v ] turtles-own [ t ]\n{procedures}"
            )],
            &Interface::default(),
            topology,
            0,
        )
        .unwrap();
        run(&mut m, "crt 1000 [ setxy random-xcor random-ycor ]");
        for (i, (set, body)) in cases.iter().enumerate() {
            let members = if *set == "patches" { 1089.0 } else { 1000.0 };
            let code = format!("go-{i}");
            run(&mut m, &code);
            let mut best = (f64::INFINITY, u64::MAX);
            for _ in 0..3 {
                let (start, cycles) = (std::time::Instant::now(), thread_cycles());
                run(&mut m, &code);
                let used = thread_cycles() - cycles;
                best = (
                    best.0.min(start.elapsed().as_nanos() as f64),
                    best.1.min(used),
                );
            }
            let per = f64::from(rounds) * members;
            println!(
                "ask {set} [ {body} ]: {:.1} ns, {:.0} cycles per member",
                best.0 / per,
                best.1 as f64 / per
            );
        }
    });
}

/// The CPU cycles the calling thread has used (Windows; 0 elsewhere), which leave out the time
/// it waited for a processor while other programs ran.
fn thread_cycles() -> u64 {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> *mut std::ffi::c_void;
            fn QueryThreadCycleTime(thread: *mut std::ffi::c_void, cycles: *mut u64) -> i32;
        }
        let mut cycles = 0u64;
        // SAFETY: the pseudo handle names the calling thread; the out value is a local.
        unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles) };
        cycles
    }
    #[cfg(not(windows))]
    {
        0
    }
}

#[test]
fn setting_own_variables_to_numbers_keeps_every_other_value_and_error() {
    with_big_stack(|| {
        let mut m = model(
            "patches-own [ v ] turtles-own [ t ] links-own [ k ] breed [ dogs dog ] dogs-own [ bark ]
             to go
               ask patches [ set v pxcor * 2 ]
               ask patch 0 0 [ set v \"a\" ]
               ask patch 1 0 [ set v v + 1 ]
               ask patch 0 0 [ set v v ]
               crt 2 [ set t who + 1 set pcolor 15 setxy 2 2 ]
               ask turtle 0 [ set v 99 ]
               create-dogs 1 [ set bark 3 set t bark ]
               ask turtle 1 [ create-link-with turtle 0 [ set k 5 set color 15 ] ]
               ask turtle 1 [ set t [ 1 2 ] ]
               ask turtle 1 [ set t t ]
             end
             to bad ask turtle 0 [ set heading \"x\" ] end",
            false,
        );
        run(&mut m, "go");
        assert_eq!(
            shown(
                &mut m,
                "map [ p -> [ v ] of p ] (list patch 0 0 patch 1 0 patch 3 0 patch 2 2)"
            ),
            "[\"a\" 3 6 99]"
        );
        assert_eq!(
            shown(&mut m, "map [ x -> [ t ] of x ] sort turtles"),
            "[1 [1 2] 3]"
        );
        assert_eq!(shown(&mut m, "[ bark ] of dog 2"), "3");
        assert_eq!(shown(&mut m, "[ (list k color) ] of link 0 1"), "[5 15]");
        assert_eq!(shown(&mut m, "[ pcolor ] of patch 0 0"), "15");
        let err = m.run("bad").unwrap_err().to_string();
        let tree = m
            .run("ask turtle 0 [ run [ -> set heading \"x\" ] ]")
            .unwrap_err()
            .to_string();
        assert_eq!(err, tree);
    });
}

#[test]
fn turtles_are_found_after_their_slots_are_packed_in_any_order() {
    with_big_stack(|| {
        let mut m = model("turtles-own [ t ]", true);
        // Deaths, then births that pack the columns, so who numbers run past their slots.
        run(
            &mut m,
            "crt 300 [ set t who ] ask turtles with [ who mod 3 != 0 ] [ die ] crt 200 [ set t who ]",
        );
        let right = "map [ x -> [ t ] of x = [ who ] of x ]";
        for order in [
            "sort turtles",
            "reverse sort turtles",
            "shuffle sort turtles",
        ] {
            let all = shown(&mut m, &format!("reduce and {right} {order}"));
            assert_eq!(all, "true", "{order}");
        }
        assert_eq!(shown(&mut m, "count turtles with [ t != who ]"), "0");
        run(
            &mut m,
            "ask turtles [ set t t + 1 ] ask turtles with [ who mod 2 = 0 ] [ die ]",
        );
        assert_eq!(shown(&mut m, "count turtles with [ t != who + 1 ]"), "0");
        assert_eq!(shown(&mut m, "[ t ] of turtle 3"), "4");
        assert_eq!(shown(&mut m, "turtle 2"), "nobody");
    });
}

/// What reporters over agentsets cost per member (run by hand, closures on or off:
/// `cargo test --release --test speed reporter_costs -- --ignored --nocapture`).
#[test]
#[ignore]
fn reporter_costs() {
    with_big_stack(|| {
        let cases = [
            ("patches", 2601.0, "[ 1 ] of patches"),
            ("patches", 2601.0, "[ v ] of patches"),
            ("patches", 2601.0, "[ pxcor ] of patches"),
            ("patches", 2601.0, "patches with [ v > 4 ]"),
            ("patches", 2601.0, "count patches with [ v > 4 ]"),
            ("patches", 2601.0, "count patches with [ true ]"),
            ("patches", 2601.0, "count patches with [ pxcor > 100 ]"),
            ("turtles", 1000.0, "[ 1 ] of turtles"),
            ("turtles", 1000.0, "[ t ] of turtles"),
            ("turtles", 1000.0, "count turtles with [ t > 4 ]"),
        ];
        let rounds = 200;
        // In procedures, which run compiled when closures are on; typed text runs on the tree.
        let procedures: String = cases
            .iter()
            .enumerate()
            .map(|(i, (_, _, r))| format!("to go-{i} repeat {rounds} [ set g {r} ] end\n"))
            .collect();
        let topology = Topology::new((-25, 25), (-25, 25), true, true).unwrap();
        let mut m = Model::new(
            language(),
            &[&format!(
                "globals [ g ] patches-own [ v ] turtles-own [ t ]\n{procedures}"
            )],
            &Interface::default(),
            topology,
            0,
        )
        .unwrap();
        run(
            &mut m,
            "ask patches [ set v random 10 ] crt 1000 [ setxy random-xcor random-ycor set t random 10 ]",
        );
        for (i, (_, members, reporter)) in cases.iter().enumerate() {
            let code = format!("go-{i}");
            run(&mut m, &code);
            let mut best = (f64::INFINITY, u64::MAX);
            for _ in 0..3 {
                let (start, cycles) = (std::time::Instant::now(), thread_cycles());
                run(&mut m, &code);
                let used = thread_cycles() - cycles;
                best = (
                    best.0.min(start.elapsed().as_nanos() as f64),
                    best.1.min(used),
                );
            }
            let per = f64::from(rounds) * members;
            println!(
                "{reporter}: {:.1} ns, {:.0} cycles per member",
                best.0 / per,
                best.1 as f64 / per
            );
        }
    });
}

const COLUMNS: &str = "
    globals [ g some-patches some-turtles ]
    breed [ cans can ]
    patches-own [ v s ]
    turtles-own [ t u ]
    cans-own [ b ]
    links-own [ k ]
    to setup
      clear-all
      ask patches [ set v random 10 set s random 10 ]
      ask patch 0 0 [ set s \"a\" ]
      ask patch 1 0 [ set s [ 1 2 ] ]
      create-turtles 12 [ setxy random-xcor random-ycor set t random 10 set u random 10 ]
      create-cans 8 [ setxy random-xcor random-ycor set t random 10 set u random 10 set b random 10 ]
      ask turtle 3 [ set u \"c\" ]
      set some-patches patches with [ pxcor > -2 ]
      set some-turtles turtles with [ who mod 3 != 1 ]
      ask turtle 5 [ die ]
      ask can 14 [ die ]
      ask turtles with [ who < 4 ] [ create-links-with other turtles with [ who < 4 ] ]
      ask links [ set k random 3 ]
    end
    to-report drawn-fast report (list count patches with [ v > 4 ] random 1000) end
    to-report drawn-slow report (list count patches with [ runresult [ -> v > 4 ] ] random 1000) end";

const COMPARISONS: [&str; 14] = [
    "X > 4",
    "X < 4",
    "X >= 4",
    "X <= 4",
    "X = 4",
    "X != 4",
    "4 < X",
    "4 > X",
    "4 <= X",
    "4 >= X",
    "4 = X",
    "4 != X",
    "X > 99999",
    "X != -1",
];

/// The forms compiled: `S` is the set, `C` the condition; those marked run after the same
/// seed, since `one-of` draws and `of` shuffles from the set's order.
const FORMS: [(&str, bool); 6] = [
    ("count S with [ C ]", false),
    ("any? S with [ C ]", false),
    ("[ self ] of S with [ C ]", true),
    ("[ count other S with [ C ] ] of one-of S", true),
    ("[ any? other S with [ C ] ] of one-of S", true),
    ("[ [ self ] of other S with [ C ] ] of one-of S", true),
];

/// A model with each comparison of `var` in each form as a procedure, since only procedures
/// are compiled, beside the same with the condition run on the evaluator; `None` when the
/// variable can't be used on that set.
fn column_model(set: &str, var: &str) -> Option<Model> {
    use logos_engine_native::value::{BreedId, PatchId, Value, Who};
    let mut code = COLUMNS.to_owned();
    for (i, c) in COMPARISONS.iter().enumerate() {
        let c = c.replace('X', var);
        let slow_c = format!("runresult [ -> {c} ]");
        for (j, (form, _)) in FORMS.iter().enumerate() {
            let fast = form.replace('S', set).replace('C', &c);
            let slow = form.replace('S', set).replace('C', &slow_c);
            code += &format!(
                "\nto-report fast-{i}-{j} report {fast} end\nto-report slow-{i}-{j} report {slow} end"
            );
        }
    }
    let topology = Topology::new((-3, 3), (-2, 2), true, true).unwrap();
    let mut m = Model::new(language(), &[&code], &Interface::default(), topology, 0).ok()?;
    run(&mut m, "random-seed 4 setup");
    // NaN can't be made in NetLogo code, but a column must still compare it as Java does.
    let world = m.world_mut();
    let v = world.patch_var("v").unwrap();
    for i in (0..world.patch_count()).step_by(5) {
        world
            .set_patch(PatchId(i as u32), v, Value::Number(f64::NAN))
            .unwrap();
    }
    let t = world.turtle_var(BreedId(0), "t").unwrap();
    for who in [0, 7, 15] {
        world
            .set_turtle(Who(who), t, Value::Number(f64::NAN))
            .unwrap();
    }
    Some(m)
}

/// `with`, `count ... with` and `any? ... with` on a variable compared with a number give what
/// the evaluator gives, member for member and in the same order (`of` starts its shuffle from
/// the set's order), with the same errors: numbers, NaN, a string or a list in the column, a
/// variable the agent lacks, breeds, fixed sets with members that have died, and links.
#[test]
fn a_variable_compared_with_a_number_gives_what_the_evaluator_gives() {
    with_big_stack(|| {
        let sets = [
            ("patches", ["v", "s", "pxcor", "pcolor", "t"].as_slice()),
            ("some-patches", ["v", "s", "pycor"].as_slice()),
            (
                "turtles",
                ["t", "u", "b", "who", "color", "xcor", "v", "s", "k"].as_slice(),
            ),
            ("cans", ["t", "b", "u", "heading", "v"].as_slice()),
            ("some-turtles", ["t", "u", "size", "pxcor"].as_slice()),
            ("links", ["k", "color", "t"].as_slice()),
        ];
        let outcome = |m: &mut Model, reporter: &str| match m.report(reporter) {
            Ok(v) => Ok(logos_engine_native::dump::dump(m.world(), &v, true)),
            Err(e) => Err(e.to_string()),
        };
        let (mut compiled, mut errors) = (Vec::new(), 0);
        for (set, vars) in sets {
            for var in vars {
                let Some(mut m) = column_model(set, var) else {
                    continue;
                };
                compiled.push(format!("{set} {var}"));
                for (i, comparison) in COMPARISONS.iter().enumerate() {
                    for (j, (form, seeded)) in FORMS.iter().enumerate() {
                        if *seeded {
                            run(&mut m, "random-seed 9");
                        }
                        let a = outcome(&mut m, &format!("fast-{i}-{j}"));
                        if *seeded {
                            run(&mut m, "random-seed 9");
                        }
                        let b = outcome(&mut m, &format!("slow-{i}-{j}"));
                        errors += usize::from(a.is_err());
                        assert_eq!(a, b, "{set} {var}: {form}, {comparison}");
                    }
                }
                // Nothing is drawn: the generator is where the evaluator leaves it.
                run(&mut m, "random-seed 2");
                let a = outcome(&mut m, "drawn-fast");
                run(&mut m, "random-seed 2");
                let b = outcome(&mut m, "drawn-slow");
                assert_eq!(a, b);
            }
        }
        for case in [
            "patches v",
            "patches s",
            "patches pxcor",
            "some-patches v",
            "turtles t",
            "turtles u",
            "turtles v",
            "cans b",
            "some-turtles t",
            "links k",
        ] {
            assert!(compiled.iter().any(|c| c == case), "{case}: {compiled:?}");
        }
        // The cases that fail (a string ordered against a number, a variable the agent
        // lacks) are among those checked.
        assert!(errors > 100, "{errors} errors");
    });
}

/// The comparison sees each member's variable as it is when `with` runs, after values of other
/// kinds have come and gone.
#[test]
fn a_column_compared_in_a_procedure_follows_its_values() {
    with_big_stack(|| {
        let mut m = model(
            &format!(
                "{COLUMNS}
                 to-report fast report (list count patches with [ s > 4 ] any? turtles with [ 4 <= u ] [ self ] of patches with [ s = 2 ] [ self ] of turtles with [ u != 3 ]) end
                 to-report slow report (list count patches with [ runresult [ -> s > 4 ] ] any? turtles with [ runresult [ -> 4 <= u ] ] [ self ] of patches with [ runresult [ -> s = 2 ] ] [ self ] of turtles with [ runresult [ -> u != 3 ] ]) end"
            ),
            false,
        );
        run(&mut m, "random-seed 6 setup");
        for step in [
            "ask patch 0 0 [ set s 7 ] ask patch 1 0 [ set s 3 ] ask turtle 3 [ set u 9 ]",
            "ask patches with [ pxcor = 2 ] [ set s \"x\" ]",
            "ask patches [ set s pxcor + pycor ] ask turtles [ set u who mod 5 ]",
            "ask n-of 5 turtles [ die ] crt 3 [ set u 8 ]",
        ] {
            run(&mut m, step);
            run(&mut m, "random-seed 1");
            let fast = m.report("fast").map_err(|e| e.to_string());
            run(&mut m, "random-seed 1");
            let slow = m.report("slow").map_err(|e| e.to_string());
            match (fast, slow) {
                (Ok(a), Ok(b)) => assert_eq!(
                    logos_engine_native::dump::dump(m.world(), &a, true),
                    logos_engine_native::dump::dump(m.world(), &b, true),
                    "{step}"
                ),
                (a, b) => assert_eq!(a.err(), b.err(), "{step}"),
            }
        }
    });
}

/// What `with` on a variable compared with a number costs per member in a procedure, which
/// is compiled when closures are on (run by hand:
/// `cargo test --release --test speed with_column_costs -- --ignored --nocapture`).
#[test]
#[ignore]
fn with_column_costs() {
    with_big_stack(|| {
        let cases = [
            (2601.0, "patches with [ v > 4 ]"),
            (2601.0, "count patches with [ v > 4 ]"),
            (2601.0, "any? patches with [ v > 99 ]"),
            (1000.0, "turtles with [ t > 4 ]"),
            (1000.0, "count turtles with [ t > 4 ]"),
            (1000.0, "count turtles with [ 4 < pxcor ]"),
        ];
        let rounds = 200;
        let procedures: String = cases
            .iter()
            .enumerate()
            .map(|(i, (_, r))| format!("to go-{i} repeat {rounds} [ set g {r} ] end\n"))
            .collect();
        let topology = Topology::new((-25, 25), (-25, 25), true, true).unwrap();
        let mut m = Model::new(
            language(),
            &[&format!(
                "globals [ g ] patches-own [ v ] turtles-own [ t ]\n{procedures}"
            )],
            &Interface::default(),
            topology,
            0,
        )
        .unwrap();
        run(
            &mut m,
            "ask patches [ set v random 10 ] crt 1000 [ setxy random-xcor random-ycor set t random 10 ]",
        );
        for (i, (members, reporter)) in cases.iter().enumerate() {
            let go = format!("go-{i}");
            run(&mut m, &go);
            let mut best = (f64::INFINITY, u64::MAX);
            for _ in 0..5 {
                let (start, cycles) = (std::time::Instant::now(), thread_cycles());
                run(&mut m, &go);
                let used = thread_cycles() - cycles;
                best = (
                    best.0.min(start.elapsed().as_nanos() as f64),
                    best.1.min(used),
                );
            }
            let per = f64::from(rounds) * members;
            println!(
                "{reporter}: {:.1} ns, {:.0} cycles per member",
                best.0 / per,
                best.1 as f64 / per
            );
        }
    });
}

#[test]
fn a_turtle_variable_of_turtles_read_in_slots_gives_what_a_reporter_gives() {
    with_big_stack(|| {
        let code = "globals [ some ] breed [ dogs dog ] turtles-own [ t ] dogs-own [ bark ]
             to setup
               clear-all
               crt 30 [ set t random 5 ]
               create-dogs 20 [ set t who set bark who * 2 ]
               ask turtle 3 [ set t \"a\" ]
               ask turtle 31 [ set t [ 1 2 ] ]
               ask turtles with [ who mod 7 = 0 ] [ die ]
               set some (turtle-set turtle 1 turtle 2 turtle 40 turtle 14)
             end";
        let mut m = model(code, true);
        run(&mut m, "setup");
        for (set, var) in [
            ("turtles", "t"),
            ("dogs", "t"),
            ("dogs", "bark"),
            ("some", "t"),
            ("turtles", "who"),
            ("turtles", "color"),
            ("turtles", "heading"),
            ("turtles", "xcor"),
            ("turtles", "label"),
            ("turtles", "breed"),
        ] {
            let fast = shown(&mut m, &format!("[ {var} ] of {set}"));
            run(&mut m, "random-seed 11");
            let fast_again = shown(&mut m, &format!("[ {var} ] of {set}"));
            run(&mut m, "random-seed 11");
            let slow = shown(&mut m, &format!("[ runresult [ -> {var} ] ] of {set}"));
            assert_eq!(fast_again, slow, "[ {var} ] of {set}");
            assert!(!fast.is_empty());
        }
        // A breed's own variable of a set with other turtles fails the same way.
        run(&mut m, "random-seed 11");
        let fast = m.report("[ bark ] of turtles").unwrap_err().to_string();
        run(&mut m, "random-seed 11");
        let slow = m
            .report("[ runresult [ -> bark ] ] of turtles")
            .unwrap_err()
            .to_string();
        assert_eq!(fast, slow);
    });
}

#[test]
fn a_variable_of_myself_gives_what_the_tree_gives() {
    with_big_stack(|| {
        let code = "globals [ g ] breed [ dogs dog ] turtles-own [ t ] dogs-own [ bark ] patches-own [ v ]
             to setup
               clear-all
               ask patches [ set v pxcor * 3 ]
               crt 5 [ setxy random-xcor random-ycor set t who * 2 ]
               create-dogs 2 [ set bark 7 set t \"x\" ]
             end
             to-report fast report [ count patches with [ v > [ t ] of myself ] ] of turtle 1 end
             to-report slow report [ count patches with [ v > runresult [ -> [ t ] of myself ] ] ] of turtle 1 end
             to-report fast2 report [ [ [ pxcor ] of myself ] of patch 2 1 ] of turtle 3 end
             to-report slow2 report [ [ runresult [ -> [ pxcor ] of myself ] ] of patch 2 1 ] of turtle 3 end
             to-report fast3 report [ [ [ bark ] of myself = 7 ] of turtle 0 ] of dog 5 end
             to-report fast4 report [ [ [ v ] of myself ] of turtle 0 ] of patch 1 1 end";
        let mut m = model(code, true);
        run(&mut m, "setup");
        assert_eq!(shown(&mut m, "fast"), shown(&mut m, "slow"));
        assert_eq!(shown(&mut m, "fast2"), shown(&mut m, "slow2"));
        assert_eq!(shown(&mut m, "fast3"), "true");
        assert_eq!(shown(&mut m, "fast4"), "3");
        // `myself` with no agent to refer to, and a turtle's own variable of a patch, fail as
        // they do on the tree.
        for (fast, slow) in [
            (
                "[ [ t ] of myself ] of patch 0 0",
                "[ runresult [ -> [ t ] of myself ] ] of patch 0 0",
            ),
            (
                "[ [ [ t ] of myself ] of turtle 0 ] of patch 0 0",
                "[ [ runresult [ -> [ t ] of myself ] ] of turtle 0 ] of patch 0 0",
            ),
        ] {
            let fast = m.report(fast).unwrap_err().to_string();
            let slow = m.report(slow).unwrap_err().to_string();
            assert_eq!(fast, slow);
        }
    });
}

#[test]
fn membership_of_an_agentset_is_found_as_its_members_list_it() {
    with_big_stack(|| {
        let code = "globals [ ps ts ls ] breed [ dogs dog ] undirected-link-breed [ bonds bond ] undirected-link-breed [ kins kin ]
             to setup
               clear-all
               crt 12 [ setxy random-xcor random-ycor ]
               create-dogs 6
               ask turtle 0 [ create-kins-with other turtles with [ who < 5 ] ]
               ask turtle 13 [ create-bonds-with other dogs ]
               set ps patches with [ pxcor > 0 ]
               set ts (turtle-set turtle 1 turtle 3 dog 14 turtle 7)
               set ls (link-set kin 0 1 bond 13 15)
               ask turtle 3 [ die ]
               ask turtle 2 [ set breed dogs ]
             end
             to-report check [ s ]
               let agents (sentence sort patches sort turtles sort links)
               report map [ a -> member? a s ] agents = map [ a -> member? a sort s ] agents
             end";
        let mut m = model(code, true);
        run(&mut m, "random-seed 2 setup");
        for set in [
            "patches",
            "ps",
            "turtles",
            "dogs",
            "ts",
            "links",
            "bonds",
            "kins",
            "ls",
            "no-patches",
        ] {
            assert_eq!(shown(&mut m, &format!("check {set}")), "true", "{set}");
        }
        // `turtle 3` is nobody there, which `member?` refuses (NetLogo 7.0.4).
        assert_eq!(
            m.report("member? turtle 3 ts").unwrap_err().to_string(),
            "MEMBER? expected input to be an agent but got NOBODY instead."
        );
        assert_eq!(
            m.report("member? nobody turtles").unwrap_err().to_string(),
            "MEMBER? expected input to be an agent but got NOBODY instead."
        );
    });
}

#[test]
fn shade_of_as_a_condition_gives_what_the_tree_gives() {
    with_big_stack(|| {
        let mut m = model(
            "patches-own [ v ]
             to setup
               clear-all
               ask patches [ set pcolor (pxcor * 17.3 + pycor * 31) - 60 set v pcolor ]
               ask patch 0 0 [ set v \"red\" ]
             end",
            true,
        );
        run(&mut m, "setup");
        for c in [
            "red",
            "(blue - 3)",
            "-15",
            "139.9",
            "140",
            "0",
            "(yellow + 4.99)",
        ] {
            let fast = shown(
                &mut m,
                &format!("count patches with [ shade-of? pcolor {c} ]"),
            );
            let slow = shown(
                &mut m,
                &format!("count patches with [ runresult [ -> shade-of? pcolor {c} ] ]"),
            );
            assert_eq!(fast, slow, "{c}");
        }
        let fast = m
            .report("count patches with [ shade-of? v red ]")
            .unwrap_err()
            .to_string();
        let slow = m
            .report("count patches with [ runresult [ -> shade-of? v red ] ]")
            .unwrap_err()
            .to_string();
        assert_eq!(fast, slow);
    });
}

#[test]
fn max_and_min_of_a_list_made_in_place_give_what_the_tree_gives() {
    with_big_stack(|| {
        let mut m = model("globals [ g ] to setup set g 3 end", true);
        run(&mut m, "setup");
        for items in [
            "0 (g - 5)",
            "g",
            "-0 0",
            "1 2 3 2 1",
            "\"a\" g",
            "g \"a\" [ 1 ] 7",
            "\"a\" \"b\"",
            "nobody",
            "(g * 2) (g / 0.5) (- g)",
        ] {
            for prim in ["max", "min"] {
                let fast = m.report(&format!("{prim} (list {items})"));
                let slow = m.report(&format!("{prim} runresult [ -> (list {items}) ]"));
                match (fast, slow) {
                    (Ok(a), Ok(b)) => assert_eq!(
                        logos_engine_native::dump::dump(m.world(), &a, true),
                        logos_engine_native::dump::dump(m.world(), &b, true),
                        "{prim} {items}"
                    ),
                    (Err(a), Err(b)) => assert_eq!(a.to_string(), b.to_string(), "{prim} {items}"),
                    (a, b) => panic!("{prim} {items}: {a:?} against {b:?}"),
                }
            }
        }
    });
}

#[test]
fn a_patch_variable_of_patches_read_from_its_column_gives_what_a_reporter_gives() {
    with_big_stack(|| {
        let code = "globals [ some ] patches-own [ v w ]
             to setup
               clear-all
               ask patches [ set v random 7 set w pxcor set pcolor random 140 ]
               ask patch 1 1 [ set w \"a\" ]
               set some patches with [ pycor > 0 ]
             end";
        let mut m = model(code, true);
        run(&mut m, "setup");
        for (set, var) in [
            ("patches", "v"),
            ("patches", "w"),
            ("patches", "pcolor"),
            ("patches", "pxcor"),
            ("patches", "plabel"),
            ("some", "v"),
            ("some", "w"),
        ] {
            run(&mut m, "random-seed 5");
            let fast = shown(&mut m, &format!("[ {var} ] of {set}"));
            run(&mut m, "random-seed 5");
            let slow = shown(&mut m, &format!("[ runresult [ -> {var} ] ] of {set}"));
            assert_eq!(fast, slow, "[ {var} ] of {set}");
        }
    });
}

#[test]
fn comparisons_with_arithmetic_give_what_the_tree_gives() {
    with_big_stack(|| {
        let mut m = model(
            "globals [ g h ] patches-own [ v ]
             to setup
               clear-all
               set g 2 set h \"x\"
               ask patches [ set v pxcor * 2 ]
               ask patch 0 0 [ set v \"a\" ]
             end",
            true,
        );
        run(&mut m, "setup");
        for c in [
            "pxcor > g - 1",
            "pxcor * 2 = v",
            "pycor + 1 <= g",
            "g - 1 != pxcor",
            "abs pxcor >= g",
            "v = pxcor * 2",
            "v < pxcor + 1",
            "pxcor + 1 = h",
            "h != pxcor + 1",
        ] {
            let fast = m.report(&format!("count patches with [ {c} ]"));
            let slow = m.report(&format!("count patches with [ runresult [ -> {c} ] ]"));
            match (fast, slow) {
                (Ok(a), Ok(b)) => assert_eq!(
                    logos_engine_native::dump::dump(m.world(), &a, true),
                    logos_engine_native::dump::dump(m.world(), &b, true),
                    "{c}"
                ),
                (Err(a), Err(b)) => assert_eq!(a.to_string(), b.to_string(), "{c}"),
                (a, b) => panic!("{c}: {a:?} against {b:?}"),
            }
        }
    });
}

#[test]
fn max_and_min_one_of_give_what_the_tree_gives() {
    with_big_stack(|| {
        let mut m = model(
            "turtles-own [ t ]
             to setup
               clear-all
               crt 30 [ setxy random-xcor random-ycor set t random 4 ]
               ask turtle 5 [ set t \"a\" ]
             end",
            true,
        );
        run(&mut m, "random-seed 4 setup");
        for (prim, key, set) in [
            ("max-one-of", "t", "turtles"),
            ("min-one-of", "t", "turtles"),
            ("max-one-of", "xcor + ycor", "turtles"),
            ("min-one-of", "distancexy 0 0", "turtles"),
            ("max-one-of", "pxcor", "patches"),
            (
                "min-one-of",
                "ifelse-value t = t [ \"a\" ] [ 1 ]",
                "turtles",
            ),
            ("max-one-of", "t", "no-turtles"),
            ("min-one-of", "t + 1", "turtles with [ who != 5 ]"),
            ("max-one-of", "round (xcor / 4)", "turtles"),
            ("min-one-of", "distance turtle 3", "turtles"),
            ("max-one-of", "abs pycor", "patches"),
            (
                "min-one-of",
                "t * 0",
                "turtles with [ who < 12 and who != 5 ]",
            ),
        ] {
            run(&mut m, "random-seed 9");
            let fast = shown(&mut m, &format!("{prim} {set} [ {key} ]"));
            run(&mut m, "random-seed 9");
            let slow = shown(&mut m, &format!("{prim} {set} [ runresult [ -> {key} ] ]"));
            assert_eq!(fast, slow, "{prim} {set} [ {key} ]");
        }
        // `distance myself` and keys that tie, from a patch and from a turtle.
        for (asker, key) in [
            ("patch 3 4", "distance myself"),
            ("patch 3 4", "t + distance myself"),
            ("patch -2 0", "round distance myself"),
            ("patch -2 0", "floor (distance myself / 5)"),
            ("turtle 7", "distance myself"),
            ("turtle 7", "precision (distance myself) 0 - t"),
        ] {
            for prim in ["min-one-of", "max-one-of"] {
                let set = if asker.starts_with("turtle") {
                    "other turtles with [ who != 5 ]"
                } else {
                    "turtles with [ who != 5 ]"
                };
                run(&mut m, "random-seed 9");
                let fast = shown(&mut m, &format!("[ {prim} {set} [ {key} ] ] of {asker}"));
                let after_fast = shown(&mut m, "random 1000000");
                run(&mut m, "random-seed 9");
                let slow = shown(
                    &mut m,
                    &format!("[ {prim} {set} [ runresult [ -> {key} ] ] ] of {asker}"),
                );
                let after_slow = shown(&mut m, "random 1000000");
                assert_eq!(fast, slow, "{asker}: {prim} {set} [ {key} ]");
                assert_eq!(after_fast, after_slow, "{asker}: {prim} {set} [ {key} ]");
            }
        }
        // A key that is arithmetic on a string is `+`'s error, as the tree gives it.
        let fast = m.report("[ min-one-of turtles [ t + distance myself ] ] of patch 0 0");
        let slow = m
            .report("[ min-one-of turtles [ runresult [ -> t + distance myself ] ] ] of patch 0 0");
        assert_eq!(fast.unwrap_err().to_string(), slow.unwrap_err().to_string());
        // `distance` as a number input: in a condition and in arithmetic.
        for c in [
            "count turtles with [ distance myself < 6 ]",
            "count turtles with [ distance myself * 2 >= 9 ]",
            "sum [ distance myself + 1 ] of turtles",
            "count turtles with [ distance turtle 2 < 5 ]",
        ] {
            // `of` takes the turtles in a random order, and a sum's last bits follow it.
            run(&mut m, "random-seed 9");
            let fast = shown(&mut m, &format!("[ {c} ] of patch 1 -1"));
            run(&mut m, "random-seed 9");
            let slow = shown(&mut m, &format!("[ runresult [ -> {c} ] ] of patch 1 -1"));
            assert_eq!(fast, slow, "{c}");
        }
        let fast = m.report("max-one-of 3 [ t ]").unwrap_err().to_string();
        let slow = m
            .report("max-one-of 3 [ runresult [ -> t ] ]")
            .unwrap_err()
            .to_string();
        assert_eq!(fast, slow);
    });
}

#[test]
fn a_true_or_false_variable_as_a_condition_gives_what_the_tree_gives() {
    with_big_stack(|| {
        let mut m = model(
            "breed [ dogs dog ] turtles-own [ sick? ] dogs-own [ wet? ] patches-own [ dry? ]
             to setup
               clear-all
               ask patches [ set dry? pxcor > 0 ]
               ask patch 0 0 [ set dry? 3 ]
               crt 10 [ set sick? who mod 3 = 0 ]
               create-dogs 3 [ set wet? true set sick? false ]
               ask turtle 2 [ set sick? \"x\" ]
             end",
            true,
        );
        run(&mut m, "setup");
        for (set, c) in [
            ("turtles with [ who != 2 ]", "sick?"),
            ("dogs", "wet?"),
            ("dogs", "not wet?"),
            ("patches with [ pxcor != 0 or pycor != 0 ]", "dry?"),
            ("turtles with [ who != 2 ]", "dry?"),
            ("turtles", "hidden?"),
            ("turtles", "sick?"),
            ("patches", "dry?"),
        ] {
            let fast = m.report(&format!("count {set} with [ {c} ]"));
            let slow = m.report(&format!("count {set} with [ runresult [ -> {c} ] ]"));
            match (fast, slow) {
                (Ok(a), Ok(b)) => assert_eq!(
                    logos_engine_native::dump::dump(m.world(), &a, true),
                    logos_engine_native::dump::dump(m.world(), &b, true),
                    "{set} {c}"
                ),
                (Err(a), Err(b)) => assert_eq!(a.to_string(), b.to_string(), "{set} {c}"),
                (a, b) => panic!("{set} {c}: {a:?} against {b:?}"),
            }
        }
    });
}

#[test]
fn anonymous_procedures_keep_their_inputs_locals_and_the_locals_they_were_made_with() {
    with_big_stack(|| {
        let mut m = model(
            "globals [ g ]
             to-report sums
               let total 0
               foreach [ 1 2 3 ] [ x -> let y x * 10 set total total + y ]
               report total
             end
             to-report nested
               let k 5
               report map [ x -> map [ y -> x + y + k ] [ 1 2 ] ] [ 10 20 ]
             end
             to-report adders
               let fs map [ n -> [ x -> x + n ] ] [ 1 2 3 ]
               report map [ f -> (runresult f 100) ] fs
             end
             to-report inner-calls
               report map [ x -> reduce [ [a b] -> a + b + x ] [ 1 2 3 ] ] [ 0 100 ]
             end
             to-report counter
               let c 0
               let bump [ -> set c c + 1 ]
               repeat 4 [ run bump ]
               report c
             end
             to-report sorted report sort-by [ [a b] -> a > b ] [ 3 1 2 ] end
             to-report filtered report filter [ x -> x mod 2 = 0 ] n-values 10 [ i -> i * i ] end",
            true,
        );
        assert_eq!(shown(&mut m, "sums"), "60");
        assert_eq!(shown(&mut m, "nested"), "[[16 17] [26 27]]");
        assert_eq!(shown(&mut m, "adders"), "[101 102 103]");
        assert_eq!(shown(&mut m, "inner-calls"), "[6 206]");
        assert_eq!(shown(&mut m, "counter"), "4");
        assert_eq!(shown(&mut m, "sorted"), "[3 2 1]");
        assert_eq!(shown(&mut m, "filtered"), "[0 4 16 36 64]");
        let err = m
            .report("(runresult [ [a b] -> a + b ] 1)")
            .unwrap_err()
            .to_string();
        assert!(err.contains("expected 2 inputs, but only got 1"), "{err}");
    });
}

#[test]
fn loops_with_nothing_in_them_halt() {
    with_big_stack(|| {
        let mut m = model(
            "globals [ g ]
             to spin-while while [ true ] [ ] end
             to spin-repeat repeat 1e15 [ ] end
             to spin-loop loop [ ] end
             to spin-timer reset-timer while [ timer < 1000 ] [ ] end",
            true,
        );
        for procedure in ["spin-while", "spin-repeat", "spin-loop", "spin-timer"] {
            let halt = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            m.set_halt(Some(halt.clone()));
            let setter = std::thread::spawn({
                let halt = halt.clone();
                move || {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    halt.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            });
            let start = std::time::Instant::now();
            let ran = m.run(procedure);
            setter.join().unwrap();
            assert!(ran.is_err(), "{procedure} ended without a halt");
            assert!(
                start.elapsed() < std::time::Duration::from_secs(1),
                "{procedure} took {:?} to halt",
                start.elapsed()
            );
        }
    });
}
