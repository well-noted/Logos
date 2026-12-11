//! The `py` extension's Python process on the native engine: what the Python code prints
//! reaches the model's output in order, a halt ends the wait for Python (and the next request
//! waits a second for the answer still to come), and the Python ends with the model. The
//! values Python and NetLogo pass each other are compared with NetLogo's in
//! `crates/logos-native-bridge/tests/py.rs`.
//!
//! Which Python `py:python3` reports: the project's confirmed one, then Logos's from
//! Settings, then NetLogo's search, with a note for one passed over, and messages that name
//! those settings.
//!
//! The tests need Python 3: `LOGOS_TEST_PYTHON` names one, else `python3` or `python` on the
//! path; without one each says so and checks nothing.

mod common;

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use logos_engine_native::eval::Error;
use logos_engine_native::{Interface, Model, ModelError, PythonSetting, Topology, Value};
use logos_syntax::Language;

fn python() -> Option<String> {
    if let Some(p) = std::env::var_os("LOGOS_TEST_PYTHON") {
        return Some(p.to_string_lossy().replace('\\', "/"));
    }
    let found = ["python3", "python"].into_iter().find(|name| {
        Command::new(name)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    });
    if found.is_none() {
        eprintln!("no Python 3 to run the py tests with: nothing checked");
    }
    found.map(String::from)
}

/// A blank model that uses `py`, its Python started: compiled with NetLogo's primitive table
/// and the bundled extensions' primitives.
fn model(python: &str) -> Model {
    let mut m = blank();
    m.run(&format!("py:setup \"{python}\"")).expect("py:setup");
    m
}

/// A blank model that uses `py`, no Python started.
fn blank() -> Model {
    let language =
        Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    Model::new(
        Arc::new(language),
        &["extensions [ py ]"],
        &interface,
        topology,
        0,
    )
    .unwrap()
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
fn what_python_prints_comes_in_order() {
    let Some(python) = python() else { return };
    let mut m = model(&python);
    m.run(
        r#"print "before"
           py:run "print('one')"
           (py:run "import sys" "print('two', file=sys.stderr)" "print('three', end='')")
           print "after"
           py:run "print(' four')"
           print "end""#,
    )
    .unwrap();
    // A line Python hasn't finished waits for the rest of it, as NetLogo prints it.
    assert_eq!(m.output(), "before\none\ntwo\nafter\nthree four\nend\n");
}

#[test]
fn a_halt_ends_the_wait_for_python() {
    let Some(python) = python() else { return };
    let mut m = model(&python);
    let halt = Arc::new(AtomicBool::new(false));
    m.set_halt(Some(halt.clone()));
    let flag = halt.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, Ordering::Relaxed);
    });
    let start = Instant::now();
    let ran = m.run(r#"py:run "import time" py:run "time.sleep(3)""#);
    assert!(
        matches!(ran, Err(ModelError::Runtime(Error::Halted))),
        "{ran:?}"
    );
    assert!(start.elapsed() < Duration::from_secs(2));
    halt.store(false, Ordering::Relaxed);
    // The sleep's answer is still to come: within a second, Python doesn't answer.
    let busy = m.report("py:runresult \"1\"").unwrap_err().to_string();
    assert!(busy.contains("Python is not responding"), "{busy}");
    // Once it has come, Python answers again, with what it had.
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(
        m.report("py:runresult \"time.time() > 0\"").unwrap(),
        Value::Boolean(true)
    );
}

#[test]
fn python_ends_with_the_model() {
    let Some(python) = python() else { return };
    let mut m = model(&python);
    let Value::Number(pid) = m
        .report("py:runresult \"__import__('os').getpid()\"")
        .unwrap()
    else {
        panic!("a number")
    };
    let pid = pid as u32;
    assert!(alive(pid));
    // A new py:setup ends the Python before it, and so does the model's end.
    m.run(&format!("py:setup \"{python}\"")).unwrap();
    assert!(!alive(pid));
    let Value::Number(second) = m
        .report("py:runresult \"__import__('os').getpid()\"")
        .unwrap()
    else {
        panic!("a number")
    };
    drop(m);
    assert!(!alive(second as u32));
}

#[test]
fn a_python_that_ended_answers_nothing() {
    let Some(python) = python() else { return };
    let mut m = model(&python);
    for _ in 0..2 {
        let ended = m.run("py:run \"import sys; sys.exit(2)\"").unwrap_err();
        assert_eq!(
            ended.to_string(),
            "Extension exception: Unable to read child process output. Try running the command again"
        );
    }
}

/// The same Python, named another way, so the tests can tell which choice was used.
fn other_spelling(python: &str) -> String {
    if python.contains('/') {
        python.replace('/', "\\")
    } else {
        format!("{python}.exe")
    }
}

fn python3(m: &mut Model) -> String {
    match m.report("py:python3").expect("py:python3") {
        Value::String(s) => s.to_string(),
        v => panic!("not a string: {v:?}"),
    }
}

#[test]
fn the_projects_python_comes_first() {
    let Some(python) = python() else { return };
    let mut m = blank();
    m.set_python(PythonSetting {
        project: Some(python.clone()),
        held: None,
        settings: Some(other_spelling(&python)),
        ..PythonSetting::default()
    });
    assert_eq!(python3(&mut m), python);
    assert_eq!(m.report("py:python").unwrap(), Value::string(&python));
    assert_eq!(m.output(), "");
    // `py:setup py:python3` starts it.
    m.run("py:setup py:python3").unwrap();
    assert_eq!(
        m.report("py:runresult \"1 + 1\"").unwrap(),
        Value::Number(2.0)
    );
}

#[test]
fn logoss_python_when_the_project_names_none() {
    let Some(python) = python() else { return };
    let mut m = blank();
    m.set_python(PythonSetting {
        settings: Some(python.clone()),
        ..Default::default()
    });
    assert_eq!(python3(&mut m), python);
    assert_eq!(m.output(), "");
}

#[test]
fn netlogos_search_when_none_is_named() {
    let mut named = blank();
    let mut unnamed = blank();
    named.set_python(PythonSetting::default());
    assert_eq!(
        named.report("py:python3").ok(),
        unnamed.report("py:python3").ok()
    );
    assert_eq!(named.output(), "");
}

#[test]
fn python_starts_with_the_environment_it_is_given() {
    let Some(python) = python() else { return };
    let mut m = blank();
    m.set_python(PythonSetting {
        env: vec![("LOGOS_TEST_WORKER".into(), "3".into())],
        ..PythonSetting::default()
    });
    m.run(&format!("py:setup \"{python}\"")).expect("py:setup");
    let read = "py:runresult \"__import__('os').environ.get('LOGOS_TEST_WORKER', '')\"";
    assert_eq!(m.report(read).unwrap(), Value::string("3"));
    // The rest of the environment is still there.
    let path = "py:runresult \"len(__import__('os').environ.get('PATH', '')) > 0\"";
    assert_eq!(m.report(path).unwrap(), Value::Boolean(true));
}

#[test]
fn an_unconfirmed_project_python_is_not_started() {
    let Some(python) = python() else { return };
    let mut m = blank();
    let held = "C:/somewhere/else/python.exe";
    m.set_python(PythonSetting {
        project: None,
        held: Some(held.into()),
        settings: Some(python.clone()),
        ..PythonSetting::default()
    });
    assert_eq!(python3(&mut m), python);
    assert_eq!(
        m.output(),
        format!(
            "The project's logos.toml names {held} as its Python, which wasn't set or allowed in Logos (it was changed outside the app, the project came with it, or it is on a network path), so the py extension doesn't start it. It uses {python} instead. Set the project's Python on the Project page, or Logos's in Settings (Running models).\n"
        )
    );
    // Said once.
    python3(&mut m);
    assert_eq!(m.output().matches("names").count(), 1);
}

#[test]
fn a_named_python_that_doesnt_run_is_passed_over() {
    let Some(python) = python() else { return };
    let mut m = blank();
    let missing = "C:/no/such/python.exe";
    m.set_python(PythonSetting {
        project: Some(missing.into()),
        held: None,
        settings: Some(python.clone()),
        ..PythonSetting::default()
    });
    assert_eq!(python3(&mut m), python);
    assert_eq!(
        m.output(),
        format!(
            "The project's Python, {missing}, doesn't run as Python 3, so the py extension doesn't use it. It uses {python} instead. Set the project's Python on the Project page, or Logos's in Settings (Running models).\n"
        )
    );
}

#[test]
fn the_messages_name_logoss_settings() {
    let mut m = blank();
    let failed = m
        .run("py:setup \"C:/no/such/python.exe\"")
        .unwrap_err()
        .to_string();
    assert!(
        failed.contains("Set the project's Python on the Project page, or Logos's in Settings (Running models), or supply the correct path as an argument to PY:SETUP."),
        "{failed}"
    );
    assert!(!failed.contains("configuration menu"), "{failed}");
}
