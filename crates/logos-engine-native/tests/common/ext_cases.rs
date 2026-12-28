//! Runs a table of answers recorded from NetLogo 7.0.4 for extension and file primitives
//! (the tables are in `tests/ext_recorded/`): every case is
//! one reporter or command run in a model with the extensions, in `carefully`, and what `g1`
//! held afterwards (the value as `word` shows it, or `ERR: ` and the error message, or the error
//! message of a command) is compared with NetLogo's. `@W@` in a case is a folder of its own,
//! where the files the cases write are compared byte for byte at the end.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use std::sync::{Arc, OnceLock};

use logos_engine_native::{Interface, Model, Topology, Value};
use logos_syntax::Language;

/// NetLogo's table with the extensions' primitives (Logos's own where it isn't saved).
fn language() -> Arc<Language> {
    static L: OnceLock<Arc<Language>> = OnceLock::new();
    L.get_or_init(|| {
        Arc::new(
            Language::from_table(&logos_syntax::builtin::with_extensions(super::table())).unwrap(),
        )
    })
    .clone()
}

/// A model of the code in the 5 by 5 world of the recordings (it wraps), with the extensions' primitives.
pub fn model(code: &str) -> Model {
    let interface = Interface {
        globals: Default::default(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-2, 2), (-2, 2), true, true).unwrap();
    Model::new(language(), &[code], &interface, topology, 0).unwrap_or_else(|e| {
        panic!(
            "the code doesn't compile: {e}
{code}"
        )
    })
}

/// A case: its name, `r` (reporter) or `c` (command), its code, and what NetLogo left in `g1`.
pub type Case = (&'static str, char, &'static str, &'static str);

fn latin1(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}

/// Runs the cases; the names in `known` are run but their answers are not compared (each has a
/// reason in its test).
#[allow(clippy::too_many_arguments)]
pub fn run(
    ext: &str,
    extra: &str,
    setup: &str,
    input_files: &[(&str, &str)],
    cases: &[Case],
    files: &[(&str, &str)],
    known: &[&str],
    per_case: bool,
) {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "logos_ext_cases_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let w = dir.to_string_lossy().replace('\\', "/");
    let mut failures = Vec::new();
    if per_case {
        // A folder of its own for each case, with a copy of the input files.
        for n in 0..cases.len() {
            std::fs::create_dir_all(dir.join(format!("c{n}"))).unwrap();
            for (name, text) in input_files {
                std::fs::write(dir.join(format!("c{n}")).join(name), latin1(text)).unwrap();
            }
        }
    } else {
        for (name, text) in input_files {
            std::fs::write(dir.join(name), latin1(text)).unwrap();
        }
    }
    for (n, (name, kind, text, want)) in cases.iter().enumerate() {
        if *kind == 'x' {
            continue;
        }
        let base = w.clone();
        let w = if per_case {
            format!("{w}/c{n}")
        } else {
            w.clone()
        };
        // A path NetLogo shows with the platform's separators.
        let wb = if cfg!(windows) {
            base.replace('/', "\\")
        } else {
            base.clone()
        };
        let text = text.replace("@W@", &w);
        let body = match kind {
            'r' => format!(
                r#"carefully [ set g1 (word {text}) ] [ set g1 (word "ERR: " error-message) ]"#
            ),
            // The whole body of `main`.
            'b' => text.clone(),
            _ => format!("carefully [ {text} ] [ set g1 error-message ]"),
        };
        let code = format!(
            "extensions [ {ext} ]\nglobals [ g1 g2 g3 g4 g5 g6 lg ]\n{extra}\nto-report snap report 0 end\nto main\n  set g1 \"\" set g2 \"\" set g3 \"\" set lg \"\"\n  {setup}\n  {body}\nend\n"
        );
        let mut m = model(&code);
        let ran = m.run("random-seed 42 main");
        let want = want.replace("@WB@", &wb).replace("@W@", &base);
        let got = match (ran, m.report(if *kind == 'b' { "lg" } else { "g1" })) {
            (Ok(_), Ok(Value::String(s))) => s.to_string(),
            // `clear-all` in a case sets `lg` to 0.
            (Ok(_), Ok(Value::Number(n))) if n == n.trunc() => format!("{}", n as i64),
            (ran, got) => format!("run {ran:?}, g1 {got:?}"),
        };
        if got != want && !known.contains(name) {
            failures.push(format!(
                "{name}: {text}\n   NetLogo: {want:?}\n   native:  {got:?}"
            ));
        }
    }
    for (name, want) in files {
        let want = latin1(want);
        let want = if cfg!(windows) {
            want
        } else {
            // NetLogo wrote these on Windows: its line separator is CR LF there, LF here.
            String::from_utf8_lossy(&want)
                .replace("\r\n", "\n")
                .into_bytes()
        };
        let got = std::fs::read(dir.join(name)).ok();
        if got.as_deref() != Some(&want[..]) {
            failures.push(format!(
                "file {name}\n   NetLogo: {:?}\n   native:  {:?}",
                String::from_utf8_lossy(&want),
                got.map(|g| String::from_utf8_lossy(&g).into_owned())
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        cases.len() + files.len(),
        failures.join("\n")
    );
}
