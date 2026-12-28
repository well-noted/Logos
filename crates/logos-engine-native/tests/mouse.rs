//! The mouse primitives with a view (`src/mouse.rs`): what `mouse-down?`, `mouse-inside?`,
//! `mouse-xcor` and `mouse-ycor` report as the pointer moves, presses and leaves the view (the
//! rules of NetLogo's dictionary), that a busy-wait on `mouse-down?` sees the button come up from
//! another thread, and that a journal of what the reads saw replays the same run exactly.
//!
//! Whether the tree, the closures or machine code run a model is fixed for a process by its
//! environment, so the test runs itself again as child processes, one for each way, and each
//! must give the expected outcome; parallel mode is tried inside each.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{blank, with_big_stack};
use logos_engine_native::eval::AtDisplay;
use logos_engine_native::{Model, MouseEntry, MouseInput, Parallel, ParallelMode};

const CODE: &str = "
    globals [ seen lit ]
    patches-own [ fire? ]
    to-report now report (list mouse-down? mouse-inside? mouse-xcor mouse-ycor) end
    ; The mouse read once at each of n displays.
    to sample-mouse [ n ]
      set seen []
      repeat n [ display set seen lput now seen ]
    end
    ; Heatwave's `light-by-click`: a fire where the button went down, then a wait for it to come up.
    to light
      if mouse-down? [
        ask patch mouse-xcor mouse-ycor [ set fire? true set pcolor red ]
        set lit lput (list mouse-xcor mouse-ycor) lit
        while [ mouse-down? ] [ ]
      ]
    end
    ; An ask whose agents read the mouse.
    to paint
      ask patches [ if mouse-down? and distancexy mouse-xcor mouse-ycor < 3 [ set pcolor blue ] ]
    end
    to start clear-all set lit [] end
";

/// Where the pointer is at each `display` of `sample-mouse`: held, inside, x, y.
const SCRIPT: [(bool, bool, f64, f64); 7] = [
    (false, true, 0.5, 0.25),
    (true, true, 2.4, -3.6),
    (true, true, 2.6, -3.4),
    // Dragged out of the view with the button held: up, outside, the last place inside kept.
    (true, false, 40.0, 40.0),
    (true, true, -16.4, 16.4),
    (false, true, -16.4, 16.4),
    (false, false, 99.0, 99.0),
];

const WATCHED: &str = "[[false true 0.5 0.25] [true true 2.4 -3.6] [true true 2.6 -3.4] \
     [false false 2.6 -3.4] [true true -16.4 16.4] [false true -16.4 16.4] [false false -16.4 16.4]]";

fn shown(m: &mut Model, reporter: &str) -> String {
    match m.report(reporter) {
        Ok(v) => logos_engine_native::dump::dump(m.world(), &v, true),
        Err(e) => panic!("{reporter}: {e}"),
    }
}

fn run(m: &mut Model, commands: &str) {
    m.run(commands)
        .unwrap_or_else(|e| panic!("{commands}: {e}"));
}

/// A model whose mouse follows [`SCRIPT`], a step at each `display`.
fn scripted() -> (Model, Arc<MouseInput>) {
    let mut m = blank(CODE);
    let mouse = MouseInput::new();
    m.set_mouse(Some(mouse.clone()));
    let step = Arc::new(Mutex::new(0usize));
    let (pointer, at) = (mouse.clone(), step.clone());
    m.set_display_hook(Some(Box::new(move |_: &mut dyn AtDisplay| {
        let mut i = at.lock().unwrap();
        let (held, inside, x, y) = SCRIPT[*i % SCRIPT.len()];
        pointer.set(held, inside, x, y);
        *i += 1;
    })));
    (m, mouse)
}

fn parallel(m: &mut Model, mode: ParallelMode) {
    m.set_parallel(Some(Parallel {
        threads: 8,
        min_agents: 1,
        mode,
    }))
    .unwrap();
}

/// What this process gives for each case, a line each.
fn outcomes() -> Vec<String> {
    let mut all = Vec::new();

    // No view: NetLogo's workspace without one.
    let mut m = blank(CODE);
    run(&mut m, "start sample-mouse 3");
    all.push(format!("no view: {}", shown(&mut m, "seen")));

    // The pointer moves, presses, drags out and back, and comes up; several times, so the
    // closures and machine code made after the first runs read it too.
    let (mut m, _) = scripted();
    for _ in 0..3 {
        m.restart_mouse_journal();
        run(&mut m, "start sample-mouse 7");
        let seen = shown(&mut m, "seen");
        all.push(format!("watched: {}", seen == WATCHED));
        if seen != WATCHED {
            all.push(seen);
        }
    }
    // Its journal replays the same values on a model with no live mouse.
    let journal = m.mouse_journal();
    let mut again = blank(CODE);
    again.replay_mouse(journal.clone());
    run(&mut again, "start sample-mouse 7");
    all.push(format!(
        "replayed: {} {}",
        shown(&mut again, "seen") == WATCHED,
        again.mouse_journal() == journal
    ));

    // A busy-wait on `mouse-down?` sees the button come up from another thread, and the
    // replay waits exactly as long, in reads.
    for mode in [None, Some(ParallelMode::Exact), Some(ParallelMode::Fast)] {
        let mut m = blank(CODE);
        if let Some(p) = mode {
            parallel(&mut m, p);
        }
        let mouse = MouseInput::new();
        m.set_mouse(Some(mouse.clone()));
        run(&mut m, "start");
        let mut lit = Vec::new();
        for (x, y) in [(3.2, -4.7), (-15.6, 16.49)] {
            m.restart_mouse_journal();
            mouse.set(true, true, x, y);
            let release = mouse.clone();
            let up = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(60));
                release.set(false, true, x, y);
            });
            run(&mut m, "light paint");
            up.join().unwrap();
            let journal = m.mouse_journal();
            let reads = m.mouse_reads();
            // Made again from the same state with the journal: the same reads, the same world.
            let before = shown(&mut m, "(list lit map [p -> [pcolor] of p] sort patches)");
            let mut again = blank(CODE);
            if let Some(p) = mode {
                parallel(&mut again, p);
            }
            run(
                &mut again,
                &format!("start set lit {}", shown(&mut m, "but-last lit")),
            );
            for (px, py) in &lit {
                run(
                    &mut again,
                    &format!("ask patch {px} {py} [ set fire? true set pcolor red ]"),
                );
            }
            again.replay_mouse(journal.clone());
            run(&mut again, "light paint");
            let same = again.mouse_reads() == reads
                && again.mouse_journal() == journal
                && shown(
                    &mut again,
                    "(list lit map [p -> [pcolor] of p] sort patches)",
                ) == before;
            lit.push((x, y));
            all.push(format!(
                "{mode:?} at {x} {y}: journal {} entries, replay the same: {same}",
                journal.len()
            ));
        }
        all.push(format!(
            "{mode:?}: lit {}, painted {}",
            shown(&mut m, "lit"),
            shown(&mut m, "count patches with [pcolor = blue]")
        ));
    }
    all
}

fn expected() -> Vec<String> {
    let mut want = vec![
        "no view: [[false false 0 0] [false false 0 0] [false false 0 0]]".to_owned(),
        "watched: true".to_owned(),
        "watched: true".to_owned(),
        "watched: true".to_owned(),
        "replayed: true true".to_owned(),
    ];
    for mode in [None, Some(ParallelMode::Exact), Some(ParallelMode::Fast)] {
        // The journal: the press, then the release.
        want.push(format!(
            "{mode:?} at 3.2 -4.7: journal 2 entries, replay the same: true"
        ));
        want.push(format!(
            "{mode:?} at -15.6 16.49: journal 2 entries, replay the same: true"
        ));
        // `paint` reads the mouse after it came up: nothing is painted.
        want.push(format!(
            "{mode:?}: lit [[3.2 -4.7] [-15.6 16.49]], painted 0"
        ));
    }
    want
}

#[test]
fn the_mouse_in_this_process() {
    let got = with_big_stack(outcomes);
    assert_eq!(got, expected());
}

#[test]
fn a_journal_entry_says_which_read_saw_the_change() {
    let (mut m, _) = scripted();
    run(&mut m, "start sample-mouse 7");
    // Each `now` makes four reads; the first display set the pointer inside, not down.
    let journal: Vec<MouseEntry> = m.mouse_journal();
    let reads: Vec<u64> = journal.iter().map(|e| e.read).collect();
    assert_eq!(reads, [0, 4, 8, 12, 16, 20, 24]);
    assert_eq!(m.mouse_reads(), 28);
    // A replay gives the host the entries it applied, for drawing where the clicks were.
    let mut again = blank(CODE);
    again.replay_mouse(journal.clone());
    run(&mut again, "start sample-mouse 7");
    assert_eq!(again.take_replayed_mouse(), journal);
    assert!(again.take_replayed_mouse().is_empty());
}

const BREAK: &str = "\n\u{1}\n";

/// As a child process: writes the outcomes to the file `LOGOS_MOUSE_OUT` names.
#[test]
fn child_writes_its_outcomes() {
    let Some(path) = std::env::var_os("LOGOS_MOUSE_OUT") else {
        return;
    };
    let all = with_big_stack(outcomes);
    std::fs::write(path, all.join(BREAK)).unwrap();
}

/// Runs this test program again as a child with this environment: what it wrote.
fn child(name: &str, env: &[(&str, &str)]) -> Vec<String> {
    let out = std::env::temp_dir().join(format!("logos-mouse-{}-{name}.txt", std::process::id()));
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
        .env("LOGOS_MOUSE_OUT", &out);
    for name in [
        "LOGOS_JIT",
        "LOGOS_NATIVE_CLOSURES",
        "LOGOS_JIT_WARM",
        "LOGOS_JIT_SYNC",
    ] {
        command.env_remove(name);
    }
    // Every body is compiled, however little it has, so the mouse is read from machine code.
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

#[test]
fn the_tree_the_closures_and_machine_code_read_the_same_mouse() {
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
    for (name, env) in ways {
        assert_eq!(child(name, env), expected(), "{name}");
    }
}
