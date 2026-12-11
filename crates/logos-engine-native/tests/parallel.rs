//! Parallel mode on small programs: which asks run their agents independently
//! and why the others don't, that 1 and 8 threads give the same world bit for bit, that
//! the exact mode gives NetLogo's results whatever the agents draw, that in the fast mode an
//! independent ask whose agents draw nothing gives NetLogo's results, and that errors, local
//! variables, nested asks and seeds behave the same on any number of threads. The conformance
//! models are run at 1 and 8 threads in `tests/conformance.rs`
//! (`conformance_models_match_netlogo_in_the_exact_mode_on_1_and_8_threads` and
//! `conformance_models_give_the_same_worlds_on_1_and_8_threads_in_the_fast_mode`).

mod common;

use common::{blank, with_big_stack};
use logos_engine_native::{Model, Parallel, ParallelMode, ParallelStats, Value};

use ParallelMode::{Exact, Fast};

/// A blank model in parallel mode with this many threads, each given as few as one agent, so
/// every independent ask of two or more agents is split between threads.
fn parallel(code: &str, threads: usize, mode: ParallelMode) -> Model {
    let mut m = blank(code);
    m.set_parallel(Some(Parallel {
        threads,
        min_agents: 1,
        mode,
    }))
    .unwrap();
    m
}

fn run(model: &mut Model, commands: &str) {
    model
        .run(commands)
        .unwrap_or_else(|e| panic!("{commands}: {e}"));
}

/// Whether two values are the same, numbers bit for bit.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.to_bits() == y.to_bits(),
        (Value::List(x), Value::List(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(a, b)| same(a, b))
        }
        (a, b) => a == b,
    }
}

fn report(model: &mut Model, reporter: &str) -> Value {
    model
        .report(reporter)
        .unwrap_or_else(|e| panic!("{reporter}: {e}"))
}

fn stats(model: &Model) -> ParallelStats {
    model.parallel_stats().expect("parallel mode")
}

const DRAWS: &str = "
    globals [ g ]
    patches-own [ x y ]
    turtles-own [ energy ]
    to setup
      clear-all
      set g 0.5
      ask patches [ set x random-float 1 set y pxcor * pycor ]
      create-turtles 50 [ setxy random-xcor random-ycor ]
      reset-ticks
    end
    to go
      ask patches [ set y y + x * g + random-normal 0 1 ]
      ask patches [ set pcolor scale-color red (sum [x] of neighbors) 0 8 ]
      ask turtles [
        rt random 360
        set energy energy + [y] of patch-here + count turtles-here + random-poisson 2
        with-local-randomness [ set label random 10 ]
        set size one-of [1 2 3]
      ]
      ask turtles [ fd 1 ]
      set g g + random-float 0.1
      tick
    end";

const DRAWS_STATE: &str = "(list
    g ticks
    map [p -> [(list pcolor x y)] of p] sort patches
    map [t -> [(list who heading xcor ycor energy label size)] of t] sort turtles)";

#[test]
fn the_exact_mode_gives_netlogos_world_on_1_and_8_threads() {
    let mut netlogo = blank(DRAWS);
    run(&mut netlogo, "random-seed 42 setup repeat 10 [ go ]");
    let expected = report(&mut netlogo, DRAWS_STATE);
    for threads in [1, 8] {
        let mut m = parallel(DRAWS, threads, Exact);
        run(&mut m, "random-seed 42 setup repeat 10 [ go ]");
        assert!(
            same(&report(&mut m, DRAWS_STATE), &expected),
            "{threads} threads"
        );
        // Only the ask that sets `pcolor` from the neighbors' sum (with no shuffle) draws
        // nothing.
        let s = stats(&m);
        assert_eq!(s.independent_asks, 10, "{s:?}");
        assert_eq!(s.threaded_asks, if threads == 1 { 0 } else { 10 });
        assert_eq!(s.redone_asks, 0);
        assert_eq!(s.dependent_asks.get("draws random numbers"), Some(&21));
        assert_eq!(s.dependent_asks.get("moves a turtle"), Some(&10));
    }
}

#[test]
fn independent_asks_give_the_same_world_on_1_and_8_threads_in_the_fast_mode() {
    let worlds: Vec<(Value, ParallelStats)> = [1, 8]
        .into_iter()
        .map(|threads| {
            let mut m = parallel(DRAWS, threads, Fast);
            run(&mut m, "random-seed 42 setup repeat 10 [ go ]");
            (report(&mut m, DRAWS_STATE), stats(&m))
        })
        .collect();
    assert!(same(&worlds[0].0, &worlds[1].0), "1 and 8 threads differ");
    // The same asks ran independently, on more than one thread only with 8.
    let (one, eight) = (&worlds[0].1, &worlds[1].1);
    assert_eq!(one.independent_asks, 1 + 3 * 10);
    assert_eq!(one.independent_asks, eight.independent_asks);
    assert_eq!(one.threaded_asks, 0);
    assert_eq!(eight.threaded_asks, eight.independent_asks);
    assert_eq!(one.dependent_asks, eight.dependent_asks);
    assert_eq!(one.dependent_asks.get("moves a turtle"), Some(&10));
}

#[test]
fn the_number_of_threads_and_agents_per_thread_does_not_change_the_world() {
    let mut netlogo = blank(DRAWS);
    run(&mut netlogo, "random-seed 7 setup repeat 5 [ go ]");
    let netlogo = report(&mut netlogo, DRAWS_STATE);
    for mode in [Exact, Fast] {
        // The exact mode's world is NetLogo's.
        let mut reference = (mode == Exact).then(|| netlogo.clone());
        for (threads, min_agents) in [(1, 1), (2, 1), (3, 7), (8, 1), (8, 64), (13, 5)] {
            let mut m = blank(DRAWS);
            m.set_parallel(Some(Parallel {
                threads,
                min_agents,
                mode,
            }))
            .unwrap();
            run(&mut m, "random-seed 7 setup repeat 5 [ go ]");
            let state = report(&mut m, DRAWS_STATE);
            match &reference {
                None => reference = Some(state),
                Some(r) => assert!(
                    same(r, &state),
                    "{mode:?}: {threads} threads, {min_agents} agents differ"
                ),
            }
        }
    }
}

#[test]
fn asks_whose_agents_draw_nothing_give_netlogos_results() {
    const LIFE: &str = "
        globals [ g ]
        patches-own [ living? n ]
        to setup
          clear-all
          ask patches [ set living? (pxcor * 7 + pycor * 3) mod 5 = 0 ]
          reset-ticks
        end
        to go
          ask patches [ set n count neighbors with [living?] ]
          ask patches [
            ifelse n = 3 [ set living? true ] [ if n != 2 [ set living? false ] ]
            set pcolor ifelse-value living? [ white ] [ black ]
          ]
          set g random 1000
          tick
        end";
    const STATE: &str = "(list g map [p -> [(list living? n pcolor)] of p] sort patches)";
    let mut netlogo = blank(LIFE);
    run(&mut netlogo, "random-seed 3 setup repeat 20 [ go ]");
    let expected = report(&mut netlogo, STATE);
    for mode in [Exact, Fast] {
        for threads in [1, 8] {
            let mut m = parallel(LIFE, threads, mode);
            run(&mut m, "random-seed 3 setup repeat 20 [ go ]");
            assert!(
                same(&report(&mut m, STATE), &expected),
                "{mode:?}, {threads} threads"
            );
            assert_eq!(stats(&m).independent_asks, 1 + 2 * 20);
            assert!(stats(&m).dependent_asks.is_empty());
        }
    }
}

#[test]
fn an_error_leaves_the_world_as_one_thread_does() {
    // In the exact mode an ask that draws runs as NetLogo's, so its agents set `x` without a
    // draw there to run on several threads.
    let code = |first: &str| {
        format!(
            "
            patches-own [ x ]
            to go
              ask patches [
                set x {first}
                if pxcor = 3 and pycor = -2 [ set x 99 error \"stop here\" ]
                set x x + 100
              ]
            end"
        )
    };
    const STATE: &str = "map [p -> [x] of p] sort patches";
    for (mode, code) in [(Fast, code("random 10")), (Exact, code("1"))] {
        // The world after the error, and the next number drawn.
        let results: Vec<(String, Value, ParallelStats, Value)> = [1, 8]
            .into_iter()
            .map(|threads| {
                let mut m = parallel(&code, threads, mode);
                run(&mut m, "random-seed 5");
                let error = m.run("go").unwrap_err().to_string();
                let world = report(&mut m, STATE);
                (error, world, stats(&m), report(&mut m, "random 1000000"))
            })
            .collect();
        assert_eq!(results[0].0, "stop here");
        assert_eq!(results[1].0, results[0].0);
        assert!(same(&results[0].1, &results[1].1), "{mode:?}");
        assert_eq!(results[1].2.threaded_asks, 1, "{mode:?}");
        assert_eq!(results[0].3, results[1].3, "{mode:?}");
        if mode == Exact {
            // As in NetLogo, whose shuffle had drawn only up to the failing patch.
            let mut netlogo = blank(&code);
            run(&mut netlogo, "random-seed 5");
            assert!(netlogo.run("go").is_err());
            assert!(same(&results[1].1, &report(&mut netlogo, STATE)));
            assert_eq!(results[1].3, report(&mut netlogo, "random 1000000"));
        }
        // The patches before the failing one finished, it kept what it set, and those after
        // it never ran.
        let Value::List(xs) = &results[0].1 else {
            panic!()
        };
        let finished = xs
            .iter()
            .filter(|v| matches!(v, Value::Number(n) if *n >= 100.0))
            .count();
        let untouched = xs.iter().filter(|v| **v == Value::ZERO).count();
        assert!(xs.contains(&Value::Number(99.0)));
        assert_eq!(finished + untouched + 1, xs.len());
        assert!(finished > 0 && untouched > 0, "{finished} {untouched}");
    }
}

#[test]
fn breeds_set_their_own_variables() {
    const CODE: &str = "
        breed [ sheep a-sheep ]
        breed [ wolves wolf ]
        sheep-own [ wool ]
        wolves-own [ fangs ]
        to setup
          clear-all
          create-sheep 30
          create-wolves 30
        end
        to go
          ask turtles [
            ifelse breed = sheep [ set wool random 10 ] [ set fangs random 10 ]
            set color random 140
          ]
        end
        to go-wrong
          ask turtles [ set color 5 set wool 1 ]
        end";
    const STATE: &str = "map [t -> [(list who color (ifelse-value breed = sheep [wool] [fangs]))] of t] sort turtles";
    for mode in [Exact, Fast] {
        let results: Vec<(Value, String, Value)> = [1, 8]
            .into_iter()
            .map(|threads| {
                let mut m = parallel(CODE, threads, mode);
                run(&mut m, "random-seed 9 setup go");
                let after_go = report(&mut m, STATE);
                // A wolf has no wool: the first wolf in the order fails, as on one thread.
                let error = m.run("go-wrong").unwrap_err().to_string();
                (after_go, error, report(&mut m, STATE))
            })
            .collect();
        assert!(same(&results[0].0, &results[1].0), "{mode:?}");
        assert_eq!(results[0].1, results[1].1);
        assert!(results[0].1.contains("WOOL"), "{}", results[0].1);
        assert!(same(&results[0].2, &results[1].2), "{mode:?}");
    }
}

#[test]
fn local_variables_inside_and_around_an_ask() {
    const CODE: &str = "
        globals [ g ]
        patches-own [ x ]
        to-report doubled [v] let w v * 2 report w end
        to go
          let k 3
          ask patches [
            let a k * pxcor
            let b random 5
            foreach [1 2 3] [ i -> set b b + i ]
            set x doubled (a + b)
          ]
        end
        to count-patches
          let total 0
          ask patches [ set total total + 1 ]
          set g total
        end
        to nested
          ask patches [
            let c 0
            ask neighbors [ set c c + random 3 ]
            set x c
          ]
        end";
    let results: Vec<(Value, ParallelStats)> = [1, 8]
        .into_iter()
        .map(|threads| {
            let mut m = parallel(CODE, threads, Fast);
            run(&mut m, "random-seed 11 go count-patches nested");
            (
                report(&mut m, "(list g map [p -> [x] of p] sort patches)"),
                stats(&m),
            )
        })
        .collect();
    assert!(same(&results[0].0, &results[1].0));
    let Value::List(parts) = &results[0].0 else {
        panic!()
    };
    assert_eq!(parts[0], Value::Number(33.0 * 33.0));
    for (_, s) in &results {
        assert_eq!(s.independent_asks, 2, "{s:?}");
        assert_eq!(
            s.dependent_asks
                .get("sets a local variable defined outside the ask"),
            Some(&1)
        );
    }
}

#[test]
fn seeds_key_the_agents_draws() {
    const CODE: &str = "patches-own [ x ] to go ask patches [ set x random-float 1 ] end";
    const STATE: &str = "map [p -> [x] of p] sort patches";
    let draw = |seed: u32, threads: usize| {
        let mut m = parallel(CODE, threads, Fast);
        run(&mut m, &format!("random-seed {seed} go"));
        report(&mut m, STATE)
    };
    assert!(same(&draw(1, 1), &draw(1, 8)));
    assert!(!same(&draw(1, 8), &draw(2, 8)));
    // Each ask has its own key, and `random-seed` starts the keys again.
    let mut m = parallel(CODE, 8, Fast);
    run(&mut m, "random-seed 1 go");
    let first = report(&mut m, STATE);
    run(&mut m, "go");
    assert!(!same(&first, &report(&mut m, STATE)));
    run(&mut m, "random-seed 1 go");
    assert!(same(&first, &report(&mut m, STATE)));
    // The draws are not NetLogo's.
    let mut netlogo = blank(CODE);
    run(&mut netlogo, "random-seed 1 go");
    assert!(!same(&first, &report(&mut netlogo, STATE)));
}

/// Which asks are independent in the fast mode, and why the others aren't. The exact mode's
/// differences are in `what_draws_in_the_exact_mode`.
#[test]
fn what_makes_agents_depend_on_one_another() {
    const DECLARATIONS: &str = "
        globals [ g ]
        breed [ walkers walker ]
        patches-own [ x ]
        turtles-own [ energy ]
        links-own [ w ]
        to-report doubled [v] let u v * 2 report u end
        to setup
          create-turtles 10 [ setxy random-xcor random-ycor ]
          ask turtles [ create-links-with other turtles ]
        end";
    let independent = [
        "ask patches [ set x mean [pcolor] of neighbors4 ]",
        "ask patches [ set x doubled pxcor ]",
        "ask patches [ foreach [1 2 3] [ i -> set x x + i ] ]",
        "ask patches [ carefully [ set x 1 / (world-width - world-width) ] [ set x -1 ] ]",
        "ask patches [ let c 0 ask neighbors [ set c c + 1 ] set x c ]",
        "ask turtles [ set energy count turtles-here + [pcolor] of patch-here ]",
        "ask turtles [ rt random 90 pd set color one-of [red blue] ]",
        "ask turtles [ set energy [x] of one-of neighbors ]",
        "ask links [ set w link-length set thickness random-float 1 ]",
        "ask patches [ set x first map [ v -> v + pxcor ] [1] ]",
    ];
    let dependent = [
        (
            "ask patches [ set x sum [x] of neighbors ]",
            "reads x of other agents, which the agents set",
        ),
        (
            "ask patches [ set x [x] of patch 0 0 ]",
            "reads x of other agents, which the agents set",
        ),
        (
            "ask turtles [ rt 10 set energy [heading] of one-of other turtles ]",
            "reads heading of other agents, which the agents set",
        ),
        (
            "ask turtles [ rt 10 set energy [patch-ahead 1] of one-of other turtles ]",
            "reads heading of other agents, which the agents set",
        ),
        ("ask turtles [ fd 1 ]", "moves a turtle"),
        ("ask turtles [ set xcor 1 ]", "moves a turtle"),
        (
            "ask turtles [ set pcolor red ]",
            "sets a variable of the patch a turtle is on",
        ),
        ("ask patches [ set g 1 ]", "sets a global variable"),
        ("ask turtles [ die ]", "kills an agent"),
        ("ask patches [ sprout 1 ]", "makes turtles"),
        (
            "ask patches [ ask neighbors [ set x 1 ] ]",
            "sets a variable of another agent",
        ),
        ("ask patches [ print x ]", "writes output"),
        (
            "ask turtles [ set breed walkers ]",
            "changes an agent's breed",
        ),
        (
            "ask patches [ run \"set x 1\" ]",
            "runs code given as text or as a value",
        ),
        (
            "ask patches [ let f [ -> 1 ] set x runresult f ]",
            "keeps an anonymous procedure as a value",
        ),
        (
            "let f [ v -> v * 2 ] ask patches [ set x first map f [1] ]",
            "runs code given as text or as a value",
        ),
        (
            "ask turtles [ create-link-with one-of other turtles ]",
            "makes links",
        ),
    ];
    with_big_stack(move || {
        for code in independent {
            let mut m = parallel(DECLARATIONS, 8, Fast);
            run(&mut m, "random-seed 1 setup");
            let before = stats(&m);
            m.run(code).unwrap_or_else(|e| panic!("{code}: {e}"));
            let after = stats(&m);
            assert_eq!(
                after.independent_asks,
                before.independent_asks + 1,
                "{code}: {:?}",
                after.dependent_asks
            );
        }
        // The asks inside a dependent ask's commands may be independent themselves, and run
        // so (`ask neighbors [ set x 1 ]`: each neighbor sets its own `x`).
        let dependent_count = |s: &ParallelStats| s.dependent_asks.values().sum::<u64>();
        for (code, reason) in dependent {
            let mut m = parallel(DECLARATIONS, 8, Fast);
            run(&mut m, "random-seed 1 setup");
            let before = stats(&m);
            let _ = m.run(code);
            let after = stats(&m);
            assert_eq!(
                dependent_count(&after),
                dependent_count(&before) + 1,
                "{code}"
            );
            assert_eq!(
                after.dependent_asks.get(reason).copied().unwrap_or(0),
                before.dependent_asks.get(reason).copied().unwrap_or(0) + 1,
                "{code}: {:?}",
                after.dependent_asks
            );
        }
    });
}

/// In the exact mode every primitive that draws makes an ask's agents depend on one another,
/// as NetLogo's numbers come from one generator drawn in turn: each of these asks is
/// independent in the fast mode and runs as NetLogo's in the exact mode, giving NetLogo's world
/// on 8 threads. The asks that draw nothing are independent in both modes.
#[test]
fn what_draws_in_the_exact_mode() {
    const DECLARATIONS: &str = "
        patches-own [ x ]
        turtles-own [ energy ]
        links-own [ w ]
        to setup
          create-turtles 10 [ setxy random-xcor random-ycor ]
          ask turtles [ create-links-with other turtles ]
        end";
    const STATE: &str = "(list map [p -> [x] of p] sort patches
        map [t -> [energy] of t] sort turtles map [k -> [w] of k] sort links random 1000000)";
    let draws = [
        "ask patches [ set x random 10 ]",
        "ask patches [ set x random-float 1 ]",
        "ask patches [ set x random-normal 0 1 ]",
        "ask patches [ set x random-exponential 1 ]",
        "ask patches [ set x random-poisson 2 ]",
        "ask patches [ set x random-xcor + random-ycor + random-pxcor + random-pycor ]",
        "ask patches [ set x one-of [1 2 3] ]",
        "ask patches [ set x length n-of 2 [1 2 3] ]",
        "ask patches [ set x count up-to-n-of 2 neighbors ]",
        "ask patches [ set x first shuffle [1 2 3] ]",
        "ask patches [ set x mean [pxcor] of neighbors ]",
        "ask patches [ let c 0 ask neighbors [ set c c + 1 ] set x c ]",
        "ask patches [ set x [pxcor] of max-one-of neighbors [pycor] ]",
        "ask patches [ set x [pxcor] of min-one-of neighbors [pycor] ]",
        "ask patches [ set x [pxcor] of one-of neighbors with [pycor > -100] ]",
        "ask patches [ set x [pxcor] of first sort-on [pycor] neighbors ]",
        "ask patches [ set x length sort-by [[a b] -> true] neighbors ]",
        "ask patches [ with-local-randomness [ set x random 10 ] ]",
        "ask turtles [ set energy ifelse-value (link-with turtle 0 = nobody) [0] [1] ]",
    ];
    let no_draws = [
        "ask patches [ set x sum [pcolor] of neighbors ]",
        "ask patches [ set x count neighbors with [pxcor > 0] ]",
        "ask patches [ set x first sort-by [[a b] -> a < b] [3 1 2] ]",
        "ask turtles [ set energy [pcolor] of patch-here + [who] of self ]",
        "ask links [ set w [who] of end1 + [who] of end2 ]",
    ];
    with_big_stack(move || {
        let run_in = |mode: Option<ParallelMode>, code: &str| {
            let mut m = match mode {
                Some(mode) => parallel(DECLARATIONS, 8, mode),
                None => blank(DECLARATIONS),
            };
            run(&mut m, "random-seed 1 setup");
            let before = m.parallel_stats();
            run(&mut m, code);
            let after = m.parallel_stats();
            (report(&mut m, STATE), before.zip(after))
        };
        for (code, drawing) in draws
            .iter()
            .map(|c| (c, true))
            .chain(no_draws.iter().map(|c| (c, false)))
        {
            let (netlogo, _) = run_in(None, code);
            let (world, stats) = run_in(Some(Exact), code);
            let (before, after) = stats.unwrap();
            assert!(same(&world, &netlogo), "{code}: not NetLogo's world");
            assert_eq!(after.redone_asks, 0, "{code}");
            let drew = after.dependent_asks.get("draws random numbers").copied();
            let drew_before = before.dependent_asks.get("draws random numbers").copied();
            if drawing {
                assert_eq!(
                    drew.unwrap_or(0),
                    drew_before.unwrap_or(0) + 1,
                    "{code}: {after:?}"
                );
            } else {
                assert_eq!(
                    after.independent_asks,
                    before.independent_asks + 1,
                    "{code}: {after:?}"
                );
            }
            let (_, stats) = run_in(Some(Fast), code);
            let (before, after) = stats.unwrap();
            assert_eq!(
                after.independent_asks,
                before.independent_asks + 1,
                "{code} in the fast mode: {after:?}"
            );
        }
    });
}

#[test]
fn parallel_mode_can_be_turned_off() {
    let mut m = parallel(DRAWS, 4, Fast);
    assert_eq!(
        m.parallel(),
        Some(Parallel {
            threads: 4,
            min_agents: 1,
            mode: Fast,
        })
    );
    m.set_parallel(None).unwrap();
    assert_eq!(m.parallel(), None);
    assert_eq!(m.parallel_stats(), None);
    // Off, the model draws as NetLogo does.
    run(&mut m, "random-seed 42 setup repeat 3 [ go ]");
    let mut netlogo = blank(DRAWS);
    run(&mut netlogo, "random-seed 42 setup repeat 3 [ go ]");
    assert!(same(
        &report(&mut m, DRAWS_STATE),
        &report(&mut netlogo, DRAWS_STATE)
    ));
}

/// A `display` inside an ask is a frame of the view for the host at each call, as when the ask
/// runs one agent at a time: the ask is never split between threads, where there is no
/// display hook (the run recorder's frames and a view stream's are made there).
#[test]
fn a_display_inside_an_ask_stays_a_call_to_the_host() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    for threads in [1, 8] {
        let mut m = parallel(
            "to go ask turtles [ set color red display ] end to setup crt 6 end",
            threads,
            Exact,
        );
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = calls.clone();
        m.set_display_hook(Some(Box::new(move |_| {
            seen.fetch_add(1, Ordering::Relaxed);
        })));
        run(&mut m, "setup go go");
        assert_eq!(calls.load(Ordering::Relaxed), 12, "{threads} threads");
        let s = stats(&m);
        assert_eq!(s.dependent_asks.get("redraws the view"), Some(&2), "{s:?}");
        assert_eq!(s.threaded_asks, 0);
    }
}
