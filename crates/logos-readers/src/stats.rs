//! Statistical-package files (SPSS `.sav` and `.zsav`, Stata `.dta`, SAS `.sas7bdat` and
//! `.xpt`), read by the project's Python with pyreadstat or pandas: no
//! license-clean Rust reader covers them. The interpreter runs with a time limit and reads a
//! private copy of the bytes, in a new empty folder made for that read (never the path the bytes came from, which could have
//! been swapped since it was checked).
//! Without Python, or without the package a format needs, the file is refused with the reason.
//!
//! How Python is started: `-E` (no `PYTHON*` variables), from that empty folder,
//! and the script takes the working folder off `sys.path` before importing anything, which is
//! what `-P` does on Python 3.11 and later. `-I` would do all of this, but it also leaves out
//! the user's site-packages, where `pip install --user` puts pandas (and where a Microsoft Store
//! Python has it); `-P` alone would stop Python 3.10 and older from starting.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::table::{Table, summarize, table_content};
use crate::{Content, ErrorKind, Limits, Range, ReadError, TableSummary};

pub(crate) fn is_stats(name: &str) -> bool {
    matches!(
        crate::extension(name).as_str(),
        "sav" | "zsav" | "dta" | "sas7bdat" | "xpt"
    )
}

/// Reads rows `first .. first + n` and prints them as JSON. pyreadstat gives variable and
/// value labels for every format; pandas reads Stata and SAS without it.
const SCRIPT: &str = r#"
import sys
sys.path[:] = [p for p in sys.path if p not in ('', '.')]
import json, math
path, first, n = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
ext = path.lower().rsplit('.', 1)[-1]
labels, vlabels = {}, {}
try:
    import pyreadstat
    fn = {'sav': pyreadstat.read_sav, 'zsav': pyreadstat.read_sav, 'dta': pyreadstat.read_dta,
          'sas7bdat': pyreadstat.read_sas7bdat, 'xpt': pyreadstat.read_xport}[ext]
    meta = fn(path, metadataonly=True)[1]
    total = meta.number_rows
    df, meta = fn(path, row_offset=first, row_limit=n)
    labels = dict(zip(meta.column_names, meta.column_labels or []))
    vlabels = meta.variable_value_labels or {}
except ImportError:
    import pandas as pd
    if ext == 'dta':
        with pd.io.stata.StataReader(path) as r:
            df = r.read(convert_categoricals=False)
            labels = r.variable_labels()
            try:
                sets = r.value_labels()
                for col, lbl in zip(df.columns, getattr(r, '_lbllist', [])):
                    if lbl and lbl in sets:
                        vlabels[col] = sets[lbl]
            except Exception:
                pass
    elif ext in ('sas7bdat', 'xpt'):
        df = pd.read_sas(path, format='xport' if ext == 'xpt' else 'sas7bdat')
    else:
        print(json.dumps({'error': 'reading SPSS files needs the Python package pyreadstat'}))
        sys.exit(0)
    total = len(df)
    df = df.iloc[first:first + n]
def cell(v):
    if v is None:
        return None
    if isinstance(v, float) and math.isnan(v):
        return None
    if isinstance(v, bytes):
        v = v.decode('latin-1')
    s = str(v)
    return None if s in ('NaT', 'nan') else s
def kind(t):
    t = str(t)
    if t.startswith('int') or t.startswith('uint'): return 'integer'
    if t.startswith('float'): return 'number'
    if t.startswith('datetime'): return 'date-time'
    if t == 'bool': return 'boolean'
    return 'text'
out = {
    'columns': [str(c) for c in df.columns],
    'types': [kind(t) for t in df.dtypes],
    'labels': [labels.get(c) or None for c in df.columns],
    'valueLabels': [[[str(k), str(v)] for k, v in (vlabels.get(c) or {}).items()] for c in df.columns],
    'rows': [[cell(v) for v in row] for row in df.itertuples(index=False, name=None)],
    'total': int(total),
}
print(json.dumps(out))
"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Output {
    error: Option<String>,
    #[serde(default)]
    columns: Vec<String>,
    #[serde(default)]
    types: Vec<String>,
    #[serde(default)]
    labels: Vec<Option<String>>,
    #[serde(default)]
    value_labels: Vec<Vec<(String, String)>>,
    #[serde(default)]
    rows: Vec<Vec<Option<String>>>,
    #[serde(default)]
    total: usize,
}

/// The start of the names of the folders Python reads in; the process id and a count follow,
/// so the helper's parent can remove a killed helper's folder ([`scratch_prefix`]).
const SCRATCH: &str = "logos-read-";

/// The names of the folders the process `pid` makes for Python.
pub(crate) fn scratch_prefix(pid: u32) -> String {
    format!("{SCRATCH}{pid}-")
}

/// A new empty folder for one read, removed with everything in it when dropped.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new() -> std::io::Result<Scratch> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir();
        let prefix = scratch_prefix(std::process::id());
        loop {
            let dir = base.join(format!("{prefix}{}", COUNT.fetch_add(1, Ordering::Relaxed)));
            // `create_dir`, not `create_dir_all`: a folder that exists already (left behind,
            // or made by someone else) is never used.
            match std::fs::create_dir(&dir) {
                Ok(()) => return Ok(Scratch(dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(
    name: &str,
    bytes: &[u8],
    first: usize,
    n: usize,
    limits: &Limits,
    python: Option<&str>,
) -> Result<Table, ReadError> {
    let python = python_of(name, python)?;
    let io = |e: std::io::Error| {
        ReadError::new(
            ErrorKind::Io,
            format!("{name}: no private copy for Python could be made: {e}"),
        )
    };
    let scratch = Scratch::new().map_err(io)?;
    let file = scratch
        .path()
        .join(format!("data.{}", crate::extension(name)));
    std::fs::write(&file, bytes).map_err(io)?;
    run_in(name, scratch.path(), &file, first, n, limits, python)
}

/// The interpreter to start, or why none is.
fn python_of<'a>(name: &str, python: Option<&'a str>) -> Result<&'a str, ReadError> {
    let python = python.ok_or_else(|| {
        ReadError::new(
            ErrorKind::Unsupported,
            format!("{name}: reading SPSS, Stata and SAS files needs Python with pandas, and no Python is set for this project; export it as CSV"),
        )
    })?;
    // A program on another computer is never started, whoever named it.
    if [r"\\", "//", r"\/", r"/\"]
        .iter()
        .any(|p| python.trim_start().starts_with(p))
    {
        return Err(ReadError::new(
            ErrorKind::Unsupported,
            format!(
                "{name}: the Python interpreter `{python}` is on a network path, and Logos never starts a program from a network path; set one on this computer"
            ),
        ));
    }
    Ok(python)
}

/// Runs the script on `file`, with `dir` as Python's working folder.
fn run_in(
    name: &str,
    dir: &Path,
    file: &Path,
    first: usize,
    n: usize,
    limits: &Limits,
    python: &str,
) -> Result<Table, ReadError> {
    let mut cmd = Command::new(python);
    cmd.arg("-E")
        .arg("-c")
        .arg(SCRIPT)
        .arg(file)
        .arg(first.to_string())
        .arg(n.to_string())
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: the app has no console, and Python would open one.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| {
        ReadError::new(
            ErrorKind::Unsupported,
            format!("{name}: Python ({python}) could not be started: {e}; export it as CSV"),
        )
    })?;
    let mut stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    let out_t = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let err_t = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > limits.time => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ReadError::new(
                    ErrorKind::TimedOut,
                    format!(
                        "{name} took longer than {} seconds to read and was left out",
                        limits.time.as_secs()
                    ),
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(ReadError::new(ErrorKind::Io, e.to_string())),
        }
    }
    let out = out_t.join().unwrap_or_default();
    let err = err_t.join().unwrap_or_default();
    let parsed: Output = match serde_json::from_str(out.trim()) {
        Ok(o) => o,
        Err(_) => {
            let last = err
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            let why = if last.contains("No module named 'pandas'") {
                "reading it needs the Python package pandas (or pyreadstat)".to_owned()
            } else if last.is_empty() {
                "Python gave no result".to_owned()
            } else {
                last.to_owned()
            };
            return Err(ReadError::malformed(name, why));
        }
    };
    if let Some(e) = parsed.error {
        return Err(ReadError::new(
            ErrorKind::Unsupported,
            format!("{name}: {e}; export it as CSV"),
        ));
    }
    let width = parsed.columns.len();
    let mut labels = parsed.labels;
    labels.resize(width, None);
    let mut value_labels = parsed.value_labels;
    value_labels.resize(width, Vec::new());
    Ok(Table {
        format: match crate::extension(name).as_str() {
            "sav" | "zsav" => "SPSS",
            "dta" => "Stata",
            _ => "SAS",
        }
        .into(),
        columns: parsed.columns,
        types: parsed.types.into_iter().map(Some).collect(),
        labels,
        value_labels,
        rows: parsed.rows,
        first_row: first,
        total_rows: Some(parsed.total),
        notes: vec!["read with the project's Python".into()],
    })
}

pub(crate) fn read(
    name: &str,
    bytes: &[u8],
    range: &Range,
    limits: &Limits,
    python: Option<&str>,
) -> Result<Content, ReadError> {
    let first = range.first_row.unwrap_or(0);
    let n = range.rows.unwrap_or(limits.rows).min(limits.rows);
    let t = run(name, bytes, first, n, limits, python)?;
    Ok(table_content(name, bytes.len() as u64, t, limits))
}

pub(crate) fn describe(
    name: &str,
    bytes: &[u8],
    limits: &Limits,
    python: Option<&str>,
) -> Result<TableSummary, ReadError> {
    let t = run(name, bytes, 0, limits.describe_rows, limits, python)?;
    Ok(summarize(name, &t))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A module in Python's working folder is not imported, even one named like
    /// the packages the script imports. Needs Python (`LOGOS_TEST_PYTHON`, else `python`).
    #[test]
    fn python_imports_nothing_from_its_working_folder() {
        let python = std::env::var("LOGOS_TEST_PYTHON").unwrap_or_else(|_| "python".into());
        if !Command::new(&python)
            .args(["-c", "import sys"])
            .output()
            .is_ok_and(|o| o.status.success())
        {
            eprintln!("skipped: no Python");
            return;
        }
        let scratch = Scratch::new().unwrap();
        let marker = scratch.path().join("ran");
        for module in ["pyreadstat", "pandas", "json", "math"] {
            std::fs::write(
                scratch.path().join(format!("{module}.py")),
                format!(
                    "open(r'{}', 'a').write('{module} ')\nraise ImportError('planted')\n",
                    marker.display()
                ),
            )
            .unwrap();
        }
        let file = scratch.path().join("data.dta");
        std::fs::write(&file, b"not really stata").unwrap();
        let r = run_in(
            "survey.dta",
            scratch.path(),
            &file,
            0,
            10,
            &Limits::default(),
            &python,
        );
        assert!(r.is_err());
        assert!(
            !marker.exists(),
            "a planted module ran: {}",
            std::fs::read_to_string(&marker).unwrap_or_default()
        );
    }

    #[test]
    fn each_read_gets_a_new_empty_folder_that_goes_away() {
        let a = Scratch::new().unwrap();
        let b = Scratch::new().unwrap();
        assert_ne!(a.path(), b.path());
        assert_eq!(std::fs::read_dir(a.path()).unwrap().count(), 0);
        let name = a.path().file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with(&scratch_prefix(std::process::id())),
            "{name}"
        );
        let kept = a.path().to_path_buf();
        drop(a);
        assert!(!kept.exists());
    }
}
