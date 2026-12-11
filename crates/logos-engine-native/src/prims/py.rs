//! The `py` extension's primitives: Python code run by a Python the model
//! names, in a process of its own ([`super::external`]) that runs the engine's own script
//! (`python.py`). What each primitive does is the extension's documentation and the answers
//! NetLogo 7.0.4 with its bundled Python extension gives (`crates/logos-native-bridge/tests/py.rs`);
//! facts from research into the extension's source (no code taken) say so where they
//! are used.
//!
//! Python's values come back as NetLogo values: a number as a number (an error when it isn't
//! finite), a string, true or false, `None` as nobody, a list or tuple as a list, and a dict
//! as a list of its keys (as strings) with their values. NetLogo's values go to Python as a
//! number (an int when NetLogo prints it as a whole number), a string, a bool, a list (without
//! the nobodies in it), an agent as a dict of its variables, and an agentset as a list of
//! them. What the Python code prints goes to the model's output, line by line, before the
//! primitive that ran it is done.

use std::path::{Path, PathBuf};

use crate::code::Node;
use crate::eval::{Env, Error, Machine, Result};
use crate::value::Value;

use super::Prim;
use super::exchange::{self, failed};
use super::external::{self, Failure, Process, Start};
use super::json::Json;

/// A `py:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PyOp {
    Setup,
    Run,
    RunResult,
    Set,
    Python,
    Python2,
    Python3,
    Path,
}

const NAMES: &[(&str, PyOp)] = &[
    ("py:setup", PyOp::Setup),
    ("py:run", PyOp::Run),
    ("py:runresult", PyOp::RunResult),
    ("py:set", PyOp::Set),
    ("py:python", PyOp::Python),
    ("py:python2", PyOp::Python2),
    ("py:python3", PyOp::Python3),
    ("py:__path", PyOp::Path),
];

impl PyOp {
    /// The `py:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<PyOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// The engine's script, which the Python runs.
const SCRIPT: &str = include_str!("python.py");

/// The Pythons the host names for `py:python3` and `py:python`, tried before the
/// search NetLogo makes without a saved path: the project's (`[python] interpreter` in
/// `logos.toml`), then Logos's own from Settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PythonSetting {
    /// The project's Python, which the user confirmed.
    pub project: Option<String>,
    /// A Python `logos.toml` names that the user hasn't confirmed, or one on a network path:
    /// never started, since a model from elsewhere must not start a program the user didn't
    /// allow. The next choice is used, and the model's output says so.
    pub held: Option<String>,
    /// Logos's Python, from Settings.
    pub settings: Option<String>,
    /// Variables added to the environment `py:setup` starts Python with, which is otherwise
    /// the engine's own: an experiment gives each worker its own, such as the address of a
    /// language model recording proxy.
    pub env: Vec<(String, String)>,
}

/// Where the messages send the user to name a Python: the app has no Python menu.
const SET_PYTHON: &str =
    "Set the project's Python on the Project page, or Logos's in Settings (Running models)";

/// A request's failure as the extension reports it.
fn failure(f: Failure) -> Error {
    match f {
        Failure::Halted => Error::Halted,
        Failure::Busy => failed(
            "Python is not responding. You can wait to see if it finishes what it's doing or restart it using py:setup",
        ),
        Failure::Ended => {
            failed("Unable to read child process output. Try running the command again")
        }
    }
}

/// A file name as Java's `File` writes it, with the system's separators.
fn java_file(name: &str) -> String {
    if cfg!(windows) {
        name.replace('/', "\\")
    } else {
        name.to_owned()
    }
}

/// Why a program couldn't be started, in the words of Java's exception, which the extension
/// gives as the details. A program that isn't there is the system's "file not found", as Java
/// reports it, whichever error the system gave.
fn java_start_error(program: &str, folder: &Path, e: &std::io::Error) -> String {
    let text = e.to_string();
    let (code, reason) = if e.kind() == std::io::ErrorKind::NotFound {
        let reason = if cfg!(windows) {
            "The system cannot find the file specified"
        } else {
            "No such file or directory"
        };
        (2, reason)
    } else {
        let reason = text
            .rsplit_once(" (os error")
            .map_or(text.as_str(), |(r, _)| r)
            .trim_end_matches('.');
        (e.raw_os_error().unwrap_or(0), reason)
    };
    let call = if cfg!(windows) { "CreateProcess " } else { "" };
    format!(
        "Cannot run program \"{program}\" (in directory \"{}\"): {call}error={code}, {reason}",
        folder.display()
    )
}

/// Why `py:setup` failed, as the extension says it: what is wrong with the file named, if
/// anything, then the details (research into the extension's source). The file is
/// found as Java finds a relative name, from the process's own folder.
fn setup_error(program: &str, details: &str) -> Error {
    let file = java_file(program);
    let path = Path::new(program);
    let what = if !path.exists() {
        format!("Expected path to Python executable but '{file}' does not exist.")
    } else if path.is_dir() {
        format!("Expected path to Python executable but '{file}' is a directory.")
    } else {
        format!("Encountered an error while running '{file}'.")
    };
    failed(format!(
        "Python failed to start. {what} {SET_PYTHON}, or supply the correct path as an argument to PY:SETUP.\n\nDetails:\n\n{details}"
    ))
}

/// `py:python3`'s and `py:python`'s error when no Python is found.
fn not_found() -> Error {
    failed(format!(
        "Couldn't find an appropriate version of Python. {SET_PYTHON}, or supply the path to a Python as an argument to PY:SETUP.\n"
    ))
}

/// A Python's version, from what `python -V` writes first: to standard output, or else to
/// standard error (Python 2).
fn version(program: &Path) -> Option<(u32, u32, u32)> {
    let out = external::command(program).arg("-V").output().ok()?;
    let line = if out.stdout.is_empty() {
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .next()?
            .to_owned()
    } else {
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()?
            .to_owned()
    };
    line.match_indices("Python ").find_map(|(at, word)| {
        let mut parts = line[at + word.len()..].splitn(3, '.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch: String = parts
            .next()?
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        Some((major, minor, patch.parse().ok()?))
    })
}

/// Whether a file's name is a Python's: `python`, then digits and dots, then perhaps `.exe`.
fn python_name(name: &str) -> bool {
    let name = name.to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    name.strip_prefix("python")
        .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

/// The Pythons in the folders of the system's path, in its order, each folder's by name.
fn path_pythons() -> Vec<PathBuf> {
    let Some(path) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    std::env::split_paths(&path)
        .filter(|dir| dir.is_dir())
        .flat_map(|dir| {
            let mut found: Vec<PathBuf> = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| python_name(&e.file_name().to_string_lossy()))
                .map(|e| std::path::absolute(e.path()).unwrap_or_else(|_| e.path()))
                .collect();
            found.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
            found
        })
        .collect()
}

/// The first Python on the path of this major version.
fn path_python(major: u32) -> Option<String> {
    path_pythons()
        .into_iter()
        .find(|p| version(p).is_some_and(|v| v.0 == major))
        .map(|p| p.display().to_string())
}

/// The search `py:python3` makes when no Python is named: the system's own `python`
/// (`python3` but on Windows) when it runs, else the first Python 3 on the path (research
/// into the extension's source).
fn python3() -> Option<String> {
    let own = if cfg!(windows) { "python" } else { "python3" };
    let runs = external::command(own)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if runs {
        Some(own.to_owned())
    } else {
        path_python(3)
    }
}

/// JSON as the extension writes it for Python: a number as NetLogo prints it, so a whole
/// number is an int.
fn json_text(json: &Json, out: &mut String) {
    match json {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Number(n) => out.push_str(&crate::dump::number(*n)),
        Json::String(s) => out.push_str(&external::quoted(s)),
        Json::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_text(item, out);
            }
            out.push(']');
        }
        Json::Object(members) => {
            out.push('{');
            for (i, (name, value)) in members.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&external::quoted(name));
                out.push(':');
                json_text(value, out);
            }
            out.push('}');
        }
    }
}

impl Machine<'_> {
    pub(super) fn exec_py(&mut self, op: PyOp, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Py(op);
        match op {
            PyOp::Setup => self.py_setup(prim, args, env),
            PyOp::Run => {
                let code = self.py_strings(prim, args, env)?;
                self.py_ask(&format!(
                    "{{\"kind\": \"run\", \"code\": {}}}",
                    external::quoted(&code)
                ))
                .map(|_| ())
            }
            PyOp::Set => {
                let name = self.string_arg(prim, args, 0, env)?;
                let value = self.arg(args, 1, env)?;
                // Nobody leaves the value out of the extension's message, and its script
                // fails to find it (research into the extension's source).
                if value == Value::Nobody {
                    self.py_process()?;
                    return Err(failed("'value'"));
                }
                let mut json = String::new();
                json_text(&self.exchange(&value, "Python")?, &mut json);
                self.py_ask(&format!(
                    "{{\"kind\": \"set\", \"name\": {}, \"value\": {json}}}",
                    external::quoted(&name)
                ))
                .map(|_| ())
            }
            _ => unreachable!("{op:?} is a reporter"),
        }
    }

    pub(super) fn eval_py(&mut self, op: PyOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Py(op);
        match op {
            PyOp::RunResult => {
                let code = self.py_strings(prim, args, env)?;
                let answer = self.py_ask(&format!(
                    "{{\"kind\": \"eval\", \"code\": {}}}",
                    external::quoted(&code)
                ))?;
                exchange::value_of(answer, "Python", |n| n)
            }
            PyOp::Python3 => self
                .py_python3()
                .map(|p| Value::string(&p))
                .ok_or_else(not_found),
            PyOp::Python2 => path_python(2)
                .map(|p| Value::string(&p))
                .ok_or_else(not_found),
            PyOp::Python => self
                .py_python3()
                .or_else(|| path_python(2))
                .map(|p| Value::string(&p))
                .ok_or_else(not_found),
            PyOp::Path => Ok(Value::list(
                path_pythons()
                    .iter()
                    .map(|p| Value::string(&p.display().to_string()))
                    .collect(),
            )),
            _ => unreachable!("{op:?} is a command"),
        }
    }

    /// The Python 3 `py:python3` reports: the project's confirmed Python, else Logos's
    /// from Settings, each when it runs as Python 3, else NetLogo's search. A Python passed
    /// over is named once in the model's output, with the one used instead.
    fn py_python3(&mut self) -> Option<String> {
        let setting = self.io.python.clone();
        let mut passed = Vec::new();
        if let Some(held) = &setting.held {
            passed.push(format!(
                "The project's logos.toml names {held} as its Python, which wasn't set or allowed in Logos (it was changed outside the app, the project came with it, or it is on a network path), so the py extension doesn't start it."
            ));
        }
        let mut chosen = None;
        for (whose, python) in [
            ("The project's Python", &setting.project),
            ("Logos's Python in Settings", &setting.settings),
        ] {
            let Some(python) = python.as_deref().map(str::trim).filter(|p| !p.is_empty()) else {
                continue;
            };
            if version(Path::new(python)).is_some_and(|v| v.0 == 3) {
                chosen = Some(python.to_owned());
                break;
            }
            passed.push(format!(
                "{whose}, {python}, doesn't run as Python 3, so the py extension doesn't use it."
            ));
        }
        let chosen = chosen.or_else(python3);
        if !passed.is_empty() {
            let then = match &chosen {
                Some(p) => format!("It uses {p} instead."),
                None => "It found no other Python.".to_owned(),
            };
            let note = format!("{} {then} {SET_PYTHON}.\n", passed.join(" "));
            if !self.io.python_notes.contains(&note) {
                self.io.print(&note, false);
                self.io.python_notes.push(note);
            }
        }
        chosen
    }

    /// The inputs, each a string, as lines of code.
    fn py_strings(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<String> {
        let lines = (0..args.len())
            .map(|i| self.string_arg(prim, args, i, env).map(|s| s.to_string()))
            .collect::<Result<Vec<_>>>()?;
        Ok(lines.join("\n"))
    }

    fn py_process(&mut self) -> Result<&mut Process> {
        self.io.py.as_deref_mut().ok_or_else(|| {
            failed(
                "Python process has not been started. Please run PY:SETUP before any other python extension primitive.",
            )
        })
    }

    /// `py:setup`: starts the Python named, with the arguments given, in the model's folder
    /// (the user's home when the model has none). It takes the place of the Python already
    /// running once it has started.
    fn py_setup(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<()> {
        let command = (0..args.len())
            .map(|i| self.string_arg(prim, args, i, env).map(|s| s.to_string()))
            .collect::<Result<Vec<_>>>()?;
        let folder = self
            .io
            .directory
            .clone()
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| {
                PathBuf::from(
                    std::env::var("USERPROFILE")
                        .or_else(|_| std::env::var("HOME"))
                        .unwrap_or_default(),
                )
            });
        let program = &command[0];
        let environment: Vec<(&str, &str)> = (self.io.python.env.iter())
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let started = Process::start(
            program,
            &command[1..],
            &["-c", SCRIPT],
            &environment,
            &folder,
            &self.io.halt,
        );
        match started {
            Ok((process, _)) => {
                self.io.py = Some(Box::new(process));
                Ok(())
            }
            Err(Start::Halted) => Err(Error::Halted),
            Err(Start::Spawn(e)) => Err(setup_error(
                program,
                &java_start_error(program, &folder, &e),
            )),
            Err(Start::Ended(printed)) => Err(setup_error(
                program,
                &format!("The process ended before it was ready.\n{printed}"),
            )),
        }
    }

    /// Sends a request to the Python and reports its value; Python's error as the extension
    /// reports it.
    fn py_ask(&mut self, request: &str) -> Result<Json> {
        self.py_process()?;
        let mut process = self.io.py.take().expect("a Python");
        let answer = process.ask(self.io, request);
        self.io.py = Some(process);
        exchange::answer(answer.map_err(failure)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_pythons_by_name() {
        for name in [
            "python",
            "python.exe",
            "Python3.EXE",
            "python3.12",
            "python3.12.exe",
        ] {
            assert!(python_name(name), "{name}");
        }
        for name in [
            "pythonw.exe",
            "python-config",
            "python3.12-config",
            "ipython",
        ] {
            assert!(!python_name(name), "{name}");
        }
    }
}
