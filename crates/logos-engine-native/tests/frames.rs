//! Frames of the view while code runs (`Model::set_frame_hook`), as NetLogo's continuous
//! updates draw them: the hook is called at the turns of loops and asks while the host's flag
//! is set, sees the world part way through a procedure, and changes nothing in the run.
//!
//! Whether the tree, the closures or machine code run a model is fixed for a process by its
//! environment, so the test runs itself again as child processes, one for each way.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use common::{blank, with_big_stack};
use logos_engine_native::eval::AtDisplay;
use logos_engine_native::{Model, Parallel, ParallelMode};

const CODE: &str = "
    globals [ xs moves ]
    to setup clear-all set xs [] set moves 0 create-turtles 5 [ setxy random-xcor random-ycor ] end
    ; One call that moves the turtles many times, with no display or tick in it.
    to walk
      repeat 20 [
        ask turtles [ fd 0.5 rt random 30 set moves moves + 1 ]
        set xs lput random 1000 xs
      ]
      let n 0
      while [ n < 10 ] [
        with-local-randomness [ ask turtles [ lt random 90 fd 0.25 ] ]
        set n n + 1
        set moves moves + 1
      ]
    end
";

const RESULT: &str = "(list xs moves [ (list xcor ycor heading) ] of turtles random 1000000)";

fn shown(m: &mut Model, reporter: &str) -> String {
    match m.report(reporter) {
        Ok(v) => logos_engine_native::dump::dump(m.world(), &v, true),
        Err(e) => panic!("{reporter}: {e}"),
    }
}

/// Runs `walk` once from seed 7. With `frames`, the flag is set before it and again at each
/// frame, so a frame comes at every turn the code stops at; each frame reads `moves` and draws
/// a random number from what it is shown, as a monitor would. Returns the run's result and the
/// `moves` each frame saw.
fn walk(frames: bool, mode: Option<ParallelMode>) -> (String, Vec<String>) {
    let mut m = blank(CODE);
    if let Some(mode) = mode {
        m.set_parallel(Some(Parallel {
            threads: 8,
            min_agents: 1,
            mode,
        }))
        .unwrap();
    }
    let due = Arc::new(AtomicBool::new(false));
    let seen = Arc::new(Mutex::new(Vec::new()));
    if frames {
        let (again, saw) = (due.clone(), seen.clone());
        m.set_frame_hook(
            due.clone(),
            Some(Box::new(move |at: &mut dyn AtDisplay| {
                let v = at.report("moves").unwrap();
                at.report("random 100").unwrap();
                saw.lock()
                    .unwrap()
                    .push(logos_engine_native::dump::dump(at.world(), &v, true));
                again.store(true, Ordering::Relaxed);
            })),
        );
    }
    m.run("random-seed 7 setup").unwrap();
    due.store(frames, Ordering::Relaxed);
    m.run("walk").unwrap();
    due.store(false, Ordering::Relaxed);
    let result = shown(&mut m, RESULT);
    let seen = seen.lock().unwrap().clone();
    (result, seen)
}

/// What this process gives: the result without frames, and whether the runs with frames
/// match it and saw the world part way through.
fn outcomes() -> Vec<String> {
    let (plain, none) = walk(false, None);
    assert!(none.is_empty(), "no frames without the hook");
    let mut all = vec![plain.clone()];
    for mode in [None, Some(ParallelMode::Exact), Some(ParallelMode::Fast)] {
        let (plain, _) = walk(false, mode);
        let (result, seen) = walk(true, mode);
        let first = seen.first().cloned().unwrap_or_default();
        let last = seen.last().cloned().unwrap_or_default();
        let parts = seen
            .iter()
            .filter_map(|s| s.parse::<f64>().ok())
            .collect::<Vec<_>>();
        let mid = parts.iter().any(|&n| n > 0.0 && n < 110.0);
        let rising = parts.windows(2).all(|w| w[0] <= w[1]);
        all.push(format!(
            "{mode:?}: same as without frames {}, frames {}, part way {mid}, in order {rising} ({first}..{last})",
            result == plain,
            if seen.len() > 3 { "many" } else { "few" },
        ));
    }
    all
}

const BREAK: &str = "\n\u{1}\n";

#[test]
fn frames_in_this_process() {
    let got = with_big_stack(outcomes);
    for line in &got[1..] {
        assert!(
            line.contains("same as without frames true")
                && line.contains("frames many")
                && line.contains("part way true")
                && line.contains("in order true"),
            "{line}"
        );
    }
}

/// As a child process: writes the outcomes to the file `LOGOS_FRAMES_OUT` names.
#[test]
fn child_writes_its_outcomes() {
    let Some(path) = std::env::var_os("LOGOS_FRAMES_OUT") else {
        return;
    };
    let all = with_big_stack(outcomes);
    std::fs::write(path, all.join(BREAK)).unwrap();
}

/// Runs this test program again as a child with this environment: what it wrote.
fn child(name: &str, env: &[(&str, &str)]) -> Vec<String> {
    let out = std::env::temp_dir().join(format!("logos-frames-{}-{name}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let exe = std::env::current_exe().unwrap();
    let runner = std::env::var("LOGOS_TEST_RUNNER").unwrap_or_default();
    let mut words = runner.split_whitespace();
    let mut command = match words.next() {
        Some(program) => {
            let mut command = std::process::Command::new(program);
            command.args(words).arg(&exe);
            command
        }
        None => std::process::Command::new(&exe),
    };
    command
        .args([
            "--exact",
            "child_writes_its_outcomes",
            "--test-threads",
            "1",
        ])
        .env("LOGOS_FRAMES_OUT", &out);
    for name in [
        "LOGOS_JIT",
        "LOGOS_NATIVE_CLOSURES",
        "LOGOS_JIT_WARM",
        "LOGOS_JIT_SYNC",
    ] {
        command.env_remove(name);
    }
    command.env("LOGOS_JIT_LEAST", "1");
    command.envs(env.iter().copied());
    let ran = command.output().unwrap();
    assert!(
        ran.status.success(),
        "the child {name} failed:\n{}\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let wrote = std::fs::read_to_string(&out)
        .unwrap_or_else(|e| panic!("the child {name} wrote nothing: {e}"));
    let _ = std::fs::remove_file(&out);
    wrote.split(BREAK).map(str::to_owned).collect()
}

/// Each way of running the code gives the same result, with frames or without, and the
/// frames come part way through `walk`. In machine code, frames come between the members of
/// an `ask` and at loop turns outside machine code, not inside a loop compiled to it.
#[test]
fn the_tree_the_closures_and_machine_code_draw_frames_part_way_and_change_nothing() {
    let mut ways: Vec<(&str, &[(&str, &str)])> = vec![
        ("tree", &[("LOGOS_NATIVE_CLOSURES", "0")]),
        (
            "closures",
            &[("LOGOS_NATIVE_CLOSURES", "1"), ("LOGOS_JIT", "0")],
        ),
    ];
    if cfg!(feature = "jit") {
        ways.push((
            "machine code",
            &[
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "0"),
                ("LOGOS_JIT_SYNC", "1"),
            ],
        ));
    }
    let mut results = Vec::new();
    for (name, env) in ways {
        let got = child(name, env);
        for line in &got[1..] {
            assert!(
                line.contains("same as without frames true")
                    && line.contains("frames many")
                    && line.contains("part way true")
                    && line.contains("in order true"),
                "{name}: {line}"
            );
        }
        results.push((name, got[0].clone()));
    }
    for (name, r) in &results[1..] {
        assert_eq!(r, &results[0].1, "{name} gives what {} gives", results[0].0);
    }
}
