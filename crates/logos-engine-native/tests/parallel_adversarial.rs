//! Parallel mode against adversarial cases: asks that the `Verdict` analysis might call
//! independent when they are not. Each case runs the same commands without parallel mode (the
//! order and semantics of NetLogo), and in parallel mode on 1 and on 8 threads (each thread
//! given as few as one agent).
//!
//! * `threads_agree_on_adversarial_asks`: 1 and 8 threads give the same world, bit for bit,
//!   whatever the case draws, in both modes.
//! * `asks_without_draws_match_the_serial_order`: for the cases whose agents draw no random
//!   numbers, the fast mode must give what the serial run gives, because only a
//!   difference from NetLogo where agents draw is accepted.
//! * `the_exact_mode_matches_the_serial_order_in_every_case`: the exact mode must give what
//!   the serial run gives in every case, drawing or not.
//!
//!

mod common;

use common::{blank, with_big_stack};
use logos_engine_native::{Model, Parallel, ParallelMode, Value};

use ParallelMode::{Exact, Fast};

const DECLARATIONS: &str = "
    globals [ out ]
    turtles-own [ en eb mates ]
    patches-own [ pv ]
    links-own [ w ]
    to-report peek [ t ] report [en] of t end
    to bump set eb eb + 1 end
    to setup
      clear-all
      create-turtles 20 [ setxy (who mod 5) (who / 5) set en who set eb 0 set mates 0 ]
      ask patches [ set pv pxcor + pycor ]
      ask turtles [ create-link-with turtle ((who + 1) mod 20) ]
      ask links [ set w 1 ]
      set out 0
      reset-ticks
    end";

const STATE: &str = "(list out ticks
    map [t -> [(list who en eb heading (ifelse-value is-agentset? mates [count mates] [-1]))] of t] sort turtles
    map [p -> [(list pcolor pv)] of p] sort patches
    map [k -> [w] of k] sort links)";

struct Case {
    name: &'static str,
    /// The commands run after setup, three times.
    commands: &'static str,
    /// Whether the agents draw random numbers (then only 1 and 8 threads are compared).
    draws: bool,
}

fn case(name: &'static str, commands: &'static str) -> Case {
    Case {
        name,
        commands,
        draws: false,
    }
}

fn drawing(name: &'static str, commands: &'static str) -> Case {
    Case {
        name,
        commands,
        draws: true,
    }
}

fn cases() -> Vec<Case> {
    vec![
        case(
            "lambda sets a local from outside the ask",
            "let total 0 ask turtles [ foreach [1 2] [ i -> set total total + i ] ] set out out + total",
        ),
        case(
            "nested lambda sets a local from outside the ask",
            "let total 0 ask turtles [ foreach [1 2] [ i -> foreach [1 2] [ j -> set total total + i * j ] ] ] set out out + total",
        ),
        case(
            "reduce over others' values the agents set",
            "ask turtles [ set en reduce + [en] of turtles ]",
        ),
        case(
            "reporter procedure reads others",
            "ask turtles [ set en peek turtle ((who + 1) mod 20) + 1 ]",
        ),
        case(
            "map with a lambda reads others",
            "ask turtles [ set en sum map [ t -> [en] of t ] sort other turtles ]",
        ),
        case(
            "foreach over others' values",
            "ask turtles [ foreach sort turtles [ t -> set en en + [en] of t ] ]",
        ),
        case(
            "agentset the agents build from a variable they set",
            "ask turtles [ set mates turtles with [ en mod 3 = [en mod 3] of myself ] set en en + count mates ]",
        ),
        case(
            "count of a filter on a variable the agents set",
            "ask turtles [ set en count turtles with [ en > 5 ] ]",
        ),
        case(
            "link neighbors' variable",
            "ask turtles [ set en en + sum [en] of link-neighbors ]",
        ),
        case(
            "links read the turtles' variables",
            "ask links [ set w w + [en] of end1 + [en] of end2 ]",
        ),
        case(
            "links read links through the turtles",
            "ask links [ set w w + sum [w] of [my-links] of end1 ]",
        ),
        case(
            "turtles read links through their ends",
            "ask turtles [ set en sum [w] of my-links ]",
        ),
        case(
            "patch reads a patch variable of a faraway patch",
            "ask patches [ set pv [pv] of patch 0 0 + 1 ]",
        ),
        case(
            "patch sets color from neighbors",
            "ask patches [ set pcolor sum [pcolor] of neighbors ]",
        ),
        case(
            "patches and turtles read each other in turn",
            "ask patches [ set pv pv + sum [en] of turtles-here ] ask turtles [ set en en + [pv] of patch-here ]",
        ),
        case(
            "turtle turns, others read heading",
            "ask turtles [ rt 10 set eb [heading] of turtle ((who + 1) mod 20) ]",
        ),
        case(
            "face another turtle, others read heading",
            "ask turtles [ face turtle ((who + 3) mod 20) set eb [heading] of turtle ((who + 1) mod 20) ]",
        ),
        case(
            "nested ask sets another agent's variable",
            "ask turtles [ ask link-neighbors [ set eb eb + 1 ] ]",
        ),
        case(
            "nested ask calls a procedure that sets",
            "ask turtles [ ask link-neighbors [ bump ] ]",
        ),
        case(
            "nested ask over the patch the turtle is on",
            "ask turtles [ ask patch-here [ set pv pv + 1 ] ]",
        ),
        case("ask self", "ask turtles [ ask self [ set en en + 1 ] ]"),
        case(
            "max-one-of on a variable the agents set",
            "ask turtles [ set en [en] of max-one-of other turtles [en] + 1 ]",
        ),
        case(
            "with-max on a variable the agents set",
            "ask turtles [ set en en + sum [en] of turtles with-max [en] ]",
        ),
        case(
            "sort-on others' variable",
            "ask turtles [ set en first sort-on [en] other turtles ]",
        ),
        case(
            "turtles-here reads own variable set",
            "ask turtles [ set en en + sum [en] of turtles-here ]",
        ),
        case(
            "neighbors of the patch the turtle is on",
            "ask turtles [ set en en + sum [pv] of [neighbors] of patch-here ]",
        ),
        case(
            "stop inside the ask",
            "ask turtles [ set eb eb + 1 if who = 3 [ stop ] set en en + 10 ]",
        ),
        case(
            "carefully around an error",
            "ask turtles [ carefully [ set en en / (who mod 2) ] [ set en -1 ] ]",
        ),
        case(
            "an error in one agent",
            "ask turtles [ set eb eb + 1 if who = 7 [ error \"x\" ] set en en + 1 ]",
        ),
        case(
            "ifelse-value of others",
            "ask turtles [ set en ifelse-value (who mod 2 = 0) [ [en] of turtle ((who + 1) mod 20) ] [ en ] ]",
        ),
        case(
            "hidden? set and read by others",
            "ask turtles [ set hidden? (who mod 2 = 0) set eb count turtles with [hidden?] ]",
        ),
        case(
            "label set and read by others",
            "ask turtles [ set label who set eb sum [label] of turtles ]",
        ),
        case(
            "color set and read through link neighbors",
            "ask turtles [ set color who set eb sum [color] of link-neighbors ]",
        ),
        case(
            "size set, in-radius reads size",
            "ask turtles [ set size 1 + who set eb sum [size] of turtles in-radius 2 ]",
        ),
        case(
            "pen-down and others read pen-mode",
            "ask turtles [ pd set eb count turtles with [pen-mode = \"down\"] ]",
        ),
        case(
            "let outside, set inside through an if",
            "let n 0 ask turtles [ if who > 3 [ set n n + 1 ] ] set out out + n",
        ),
        case("global set", "ask turtles [ set out out + 1 ]"),
        case(
            "read others after own set",
            "ask turtles [ set en who set eb sum [en] of turtles ]",
        ),
        drawing(
            "draw then read others",
            "ask turtles [ set en random 10 set eb sum [en] of turtles ]",
        ),
        drawing(
            "draw in a nested read-only ask",
            "ask turtles [ let s 0 ask link-neighbors [ set s s + random 3 ] set eb eb + s ]",
        ),
        drawing(
            "with-local-randomness around an ask",
            "with-local-randomness [ ask turtles [ set eb random 100 ] ] ask turtles [ set en random 100 ]",
        ),
        drawing(
            "independent asks one after another",
            "ask turtles [ set en random 100 ] ask turtles [ set eb en + random 100 ]",
        ),
    ]
}

fn make(threads: Option<(usize, ParallelMode)>) -> Model {
    let mut m = blank(DECLARATIONS);
    if let Some((threads, mode)) = threads {
        m.set_parallel(Some(Parallel {
            threads,
            min_agents: 1,
            mode,
        }))
        .unwrap();
    }
    m
}

/// The world after the case (read even after an error: what the agents set before it
/// counts), with the error text if there was one.
fn outcome(threads: Option<(usize, ParallelMode)>, c: &Case) -> (Value, Option<String>) {
    let mut m = make(threads);
    m.run("random-seed 42 setup").unwrap();
    let ran = m.run(&format!("repeat 3 [ {} tick ]", c.commands));
    let world = m
        .report(STATE)
        .unwrap_or_else(|en| panic!("{}: {en}", c.name));
    (world, ran.err().map(|en| en.to_string()))
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.to_bits() == y.to_bits(),
        (Value::List(x), Value::List(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(a, b)| same(a, b))
        }
        (a, b) => a == b,
    }
}

fn agree(a: &(Value, Option<String>), b: &(Value, Option<String>)) -> bool {
    same(&a.0, &b.0) && a.1 == b.1
}

#[test]
fn threads_agree_on_adversarial_asks() {
    for mode in [Exact, Fast] {
        let bad: Vec<&str> = with_big_stack(move || {
            cases()
                .iter()
                .filter(|c| !agree(&outcome(Some((1, mode)), c), &outcome(Some((8, mode)), c)))
                .map(|c| c.name)
                .collect()
        });
        assert!(bad.is_empty(), "{mode:?}: 1 and 8 threads differ: {bad:?}");
    }
}

#[test]
fn asks_without_draws_match_the_serial_order() {
    let bad: Vec<&str> = with_big_stack(|| {
        cases()
            .iter()
            .filter(|c| !c.draws)
            .filter(|c| !agree(&outcome(None, c), &outcome(Some((8, Fast)), c)))
            .map(|c| c.name)
            .collect()
    });
    assert!(
        bad.is_empty(),
        "parallel mode differs from the serial run: {bad:?}"
    );
}

#[test]
fn the_exact_mode_matches_the_serial_order_in_every_case() {
    let bad: Vec<&str> = with_big_stack(|| {
        cases()
            .iter()
            .filter(|c| !agree(&outcome(None, c), &outcome(Some((8, Exact)), c)))
            .map(|c| c.name)
            .collect()
    });
    assert!(
        bad.is_empty(),
        "the exact mode differs from the serial run: {bad:?}"
    );
}

/// What parallel mode decided for each case, so a reader can see the cases are not all
/// dependent (which would make the two tests above empty). Run with `--nocapture`.
#[test]
fn verdicts_for_each_case() {
    for mode in [Exact, Fast] {
        let independent = with_big_stack(move || {
            let mut independent = Vec::new();
            for c in cases() {
                let mut m = make(Some((8, mode)));
                m.run("random-seed 42 setup").unwrap();
                let _ = m.run(&format!("repeat 3 [ {} tick ]", c.commands));
                let s = m.parallel_stats().unwrap();
                println!(
                    "{mode:?} {:<70} independent {} threaded {} dependent {:?}",
                    c.name, s.independent_asks, s.threaded_asks, s.dependent_asks
                );
                if s.independent_asks > 0 {
                    independent.push(c.name);
                }
            }
            independent
        });
        assert!(
            independent.len() >= 5,
            "{mode:?}: almost every case is dependent"
        );
    }
}

/// `with-local-randomness` promises that what runs inside it doesn't change the random numbers
/// after it. In parallel mode an independent ask inside it must not either.
#[test]
fn local_randomness_leaves_later_asks_alone() {
    for mode in [Exact, Fast] {
        let (with, without) = with_big_stack(move || {
            let run = |commands: &str| {
                let mut m = make(Some((8, mode)));
                m.run("random-seed 42 setup").unwrap();
                m.run(commands).unwrap();
                m.report("map [t -> [en] of t] sort turtles").unwrap()
            };
            (
                run(
                    "with-local-randomness [ ask turtles [ set eb random 100 ] ] ask turtles [ set en random 1000000 ]",
                ),
                run("ask turtles [ set en random 1000000 ]"),
            )
        });
        assert!(same(&with, &without), "{mode:?}: {with:?} vs {without:?}");
    }
}
