//! The `sr` extension's R process on the native engine: what the R code prints reaches the
//! model's output in order (and a sink takes it, as in R), a halt ends the wait for R, and R
//! ends with the model. The values R and NetLogo pass each other are compared with NetLogo's
//! in `crates/logos-native-bridge/tests/sr.rs`.
//!
//! The tests need R: `LOGOS_TEST_R` names `Rscript` or its folder, else `Rscript` on the path,
//! else (on Windows) the newest R in `C:\Program Files\R`; without one each says so and checks
//! nothing.

mod common;

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use logos_engine_native::eval::Error;
use logos_engine_native::{Interface, Model, ModelError, Topology, Value};
use logos_syntax::Language;

/// The folder of the `Rscript` the tests run: empty when it is on the path already.
fn r_folder() -> Option<PathBuf> {
    if let Some(r) = std::env::var_os("LOGOS_TEST_R") {
        let r = PathBuf::from(r);
        return Some(if r.is_dir() {
            r
        } else {
            r.parent()?.to_path_buf()
        });
    }
    let on_path = Command::new("Rscript")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if on_path {
        return Some(PathBuf::new());
    }
    if cfg!(windows) {
        let mut found: Vec<PathBuf> = std::fs::read_dir("C:\\Program Files\\R")
            .ok()?
            .flatten()
            .map(|e| e.path().join("bin"))
            .filter(|bin| bin.join("Rscript.exe").is_file())
            .collect();
        found.sort();
        return found.pop();
    }
    None
}

/// Puts the R the tests run first on this process's path, once; false when there is no R.
fn with_r() -> bool {
    static PATH: Once = Once::new();
    let Some(folder) = r_folder() else {
        eprintln!("no R to run the sr tests with: nothing checked");
        return false;
    };
    PATH.call_once(|| {
        if folder.as_os_str().is_empty() {
            return;
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![folder];
        paths.extend(std::env::split_paths(&path));
        let joined = std::env::join_paths(paths).expect("a path");
        // SAFETY: set once, before any test here starts R; the tests read the environment
        // only through the processes they start after it.
        unsafe { std::env::set_var("PATH", joined) };
    });
    true
}

/// A blank model that uses `sr`, its R started: compiled with NetLogo's primitive table and
/// the bundled extensions' primitives.
fn model() -> Model {
    let language =
        Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    let mut m = Model::new(
        Arc::new(language),
        &["extensions [ sr ]"],
        &interface,
        topology,
        0,
    )
    .unwrap();
    m.run("sr:setup").expect("sr:setup");
    m
}

/// Whether a process with this number runs.
fn alive(pid: u32) -> bool {
    if cfg!(windows) {
        let out = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .expect("tasklist");
        String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
    } else {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .is_ok_and(|s| s.success())
    }
}

#[test]
fn what_r_prints_comes_in_order() {
    if !with_r() {
        return;
    }
    let mut m = model();
    m.run(
        r#"print "before"
           sr:run "print(1:3)"
           sr:run "message('to stderr')"
           sr:run "cat('no line break')"
           print "after"
           sr:run "cat(' and the rest\n')"
           sr:run "x <- as.numeric('a')"
           sr:run "sink(tempfile())" sr:run "print('sunk')" sr:run "sink()"
           print "end""#,
    )
    .unwrap();
    // Each request's output is ordered by the request; what one request prints on both of R's
    // streams has no order (two pipes), so the two kinds are printed by requests of their own.
    // A line R hasn't finished waits for the rest of it; a warning ends the code with a line
    // that gives it, as in NetLogo; what a sink takes isn't printed.
    assert_eq!(
        m.output(),
        "before\n[1] 1 2 3\nto stderr\nafter\nno line break and the rest\nWarning from R environment:  NAs introduced by coercion\nend\n"
    );
}

#[test]
fn a_halt_ends_the_wait_for_r() {
    if !with_r() {
        return;
    }
    let mut m = model();
    let halt = Arc::new(AtomicBool::new(false));
    m.set_halt(Some(halt.clone()));
    let flag = halt.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, Ordering::Relaxed);
    });
    let start = Instant::now();
    let ran = m.run(r#"sr:run "Sys.sleep(3)""#);
    assert!(
        matches!(ran, Err(ModelError::Runtime(Error::Halted))),
        "{ran:?}"
    );
    assert!(start.elapsed() < Duration::from_secs(2));
    halt.store(false, Ordering::Relaxed);
    let busy = m.report("sr:runresult \"1\"").unwrap_err().to_string();
    assert!(
        busy.contains("SimpleR Extension is not responding"),
        "{busy}"
    );
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(m.report("sr:runresult \"2\"").unwrap(), Value::Number(2.0));
}

#[test]
fn r_ends_with_the_model() {
    if !with_r() {
        return;
    }
    let mut m = model();
    let Value::Number(pid) = m.report("sr:runresult \"Sys.getpid()\"").unwrap() else {
        panic!("a number")
    };
    let pid = pid as u32;
    assert!(alive(pid));
    m.run("sr:setup").unwrap();
    assert!(!alive(pid));
    let Value::Number(second) = m.report("sr:runresult \"Sys.getpid()\"").unwrap() else {
        panic!("a number")
    };
    drop(m);
    assert!(!alive(second as u32));
}

#[test]
fn an_r_that_quit_answers_nothing() {
    if !with_r() {
        return;
    }
    let mut m = model();
    for _ in 0..2 {
        let ended = m.run("sr:run \"quit()\"").unwrap_err();
        assert_eq!(
            ended.to_string(),
            "Extension exception: Unable to read child process output. Try running the command again"
        );
    }
}
