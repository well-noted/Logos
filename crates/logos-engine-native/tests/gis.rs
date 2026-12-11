//! The `gis:` primitives on the native engine: the model that recorded
//! the gis extension's outputs in NetLogo 7.0.4 (`crates/logos-geo/tests/gis/record-gis.nlogox`)
//! runs its `record` procedure on the engine, in a copy of its folder, and the file it writes
//! is compared with NetLogo's (`gis-recorded.txt`), key by key, with the tolerances and the two
//! known differences of `crates/logos-geo/tests/gis_match.rs`. The model is compiled with
//! NetLogo's primitive table for the gis extension, saved by `cargo xtask conformance record`
//! (`primitives-gis.json`, test data), so no NetLogo is needed.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{recordings, with_big_stack};
use logos_engine_native::{Interface, Model, Topology};
use logos_nlogox::Nlogox;
use logos_protocol::PrimitivesResult;
use logos_syntax::Language;

fn gis_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../logos-geo/tests/gis")
}

/// The primitive table with the gis extension's primitives: NetLogo's as saved, or where it
/// isn't (it is never published) Logos's own with the extensions' primitives.
fn gis_language() -> Arc<Language> {
    let path = recordings().join("primitives-gis.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!(
            "note: no saved primitive table ({}, never published); compiling with \
             Logos's own table",
            path.display()
        );
        return logos_syntax::builtin::language();
    };
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let table: PrimitivesResult = serde_json::from_value(file["primitives"].clone()).unwrap();
    Arc::new(Language::from_table(&table).unwrap())
}

/// Copies the recording model and its datasets into a folder of their own, so the file the
/// model writes doesn't replace NetLogo's.
fn copy_of_the_model() -> PathBuf {
    let to = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gis-record");
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(to.join("data")).unwrap();
    std::fs::copy(
        gis_dir().join("record-gis.nlogox"),
        to.join("record-gis.nlogox"),
    )
    .unwrap();
    for entry in std::fs::read_dir(gis_dir().join("data")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), to.join("data").join(entry.file_name())).unwrap();
    }
    to
}

/// A value as `file-write` writes it.
#[derive(Debug, Clone, PartialEq)]
enum Lit {
    Num(f64),
    Str(String),
    Bool(bool),
    Nobody,
    List(Vec<Lit>),
    /// An extension value, `{{...}}`, or a word that isn't one of the above.
    Other(String),
}

struct Reader<'t> {
    text: &'t [u8],
    at: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        while self.at < self.text.len() && self.text[self.at].is_ascii_whitespace() {
            self.at += 1;
        }
    }

    fn value(&mut self) -> Option<Lit> {
        self.space();
        let c = *self.text.get(self.at)?;
        Some(match c {
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.space();
                    if self.text.get(self.at) == Some(&b']') {
                        self.at += 1;
                        break Lit::List(items);
                    }
                    items.push(self.value()?);
                }
            }
            b'"' => {
                self.at += 1;
                let mut out = Vec::new();
                while let Some(&c) = self.text.get(self.at) {
                    self.at += 1;
                    match c {
                        b'"' => break,
                        b'\\' => {
                            let e = self.text[self.at];
                            self.at += 1;
                            out.push(match e {
                                b'n' => b'\n',
                                b't' => b'\t',
                                b'r' => b'\r',
                                e => e,
                            });
                        }
                        c => out.push(c),
                    }
                }
                Lit::Str(String::from_utf8(out).unwrap())
            }
            b'{' => {
                let start = self.at;
                let mut depth = 0;
                while let Some(&c) = self.text.get(self.at) {
                    self.at += 1;
                    match c {
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                Lit::Other(String::from_utf8_lossy(&self.text[start..self.at]).into())
            }
            _ => {
                let start = self.at;
                while self.at < self.text.len()
                    && !self.text[self.at].is_ascii_whitespace()
                    && !matches!(self.text[self.at], b'[' | b']')
                {
                    self.at += 1;
                }
                let word = std::str::from_utf8(&self.text[start..self.at]).unwrap();
                match word {
                    "true" => Lit::Bool(true),
                    "false" => Lit::Bool(false),
                    "nobody" => Lit::Nobody,
                    "NaN" => Lit::Num(f64::NAN),
                    "Infinity" => Lit::Num(f64::INFINITY),
                    "-Infinity" => Lit::Num(f64::NEG_INFINITY),
                    w => w.parse().map_or_else(|_| Lit::Other(w.into()), Lit::Num),
                }
            }
        })
    }
}

/// The keys and values of a recorded file, in order.
fn read(path: &Path) -> Vec<(String, Lit)> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let mut r = Reader {
                text: line.as_bytes(),
                at: 0,
            };
            let Some(Lit::Str(key)) = r.value() else {
                panic!("a line without a key: {line}");
            };
            let value = r
                .value()
                .unwrap_or_else(|| panic!("{key}: no value: {line}"));
            (key, value)
        })
        .collect()
}

fn is_error(v: &Lit) -> bool {
    matches!(v, Lit::List(items) if items.first() == Some(&Lit::Str("error".into())))
}

/// The tolerance `gis_match.rs` gives each key.
fn tolerance(key: &str) -> (f64, f64) {
    if key.contains("BICUBIC") {
        (1e-5, 0.0)
    } else if key == "envelope places" {
        (1e-3, 0.0)
    } else if key == "vertices places" || key == "project-lat-lon" {
        (1e-5, 0.0)
    } else {
        (1e-9, 1e-12)
    }
}

/// Where the engine's value differs from NetLogo's: two errors are the same whatever their
/// messages, and numbers are within the key's tolerance (NaN equals NaN).
fn difference(recorded: &Lit, ours: &Lit, tol: (f64, f64), at: &str) -> Option<String> {
    if is_error(recorded) && is_error(ours) {
        return None;
    }
    match (recorded, ours) {
        (Lit::Num(a), Lit::Num(b)) => {
            let same = (a.is_nan() && b.is_nan())
                || a == b
                || (a - b).abs() <= tol.0 + tol.1 * a.abs().max(b.abs());
            (!same).then(|| format!("{at}: NetLogo {a}, engine {b}"))
        }
        (Lit::List(a), Lit::List(b)) => {
            if a.len() != b.len() {
                return Some(format!("{at}: {} items in NetLogo's, {}", a.len(), b.len()));
            }
            a.iter()
                .zip(b)
                .enumerate()
                .find_map(|(i, (x, y))| difference(x, y, tol, &format!("{at}[{i}]")))
        }
        (a, b) => (a != b).then(|| format!("{at}: NetLogo {a:?}, engine {b:?}")),
    }
}

/// The same as in `gis_match.rs`.
const KNOWN_DIFFERENCES: &[&str] = &["intersects polygons-dataset per turtle", "applied "];

/// `record-gis.nlogox` runs on the native engine and writes, for every key NetLogo recorded,
/// the value NetLogo wrote, but for the two known differences.
#[test]
fn the_gis_recording_model_gives_netlogos_values() {
    let (lines, problems) = with_big_stack(|| {
        let dir = copy_of_the_model();
        let nlogox =
            Nlogox::parse(std::fs::read_to_string(dir.join("record-gis.nlogox")).unwrap()).unwrap();
        // The model's view: patches -20 to 20 by -15 to 15, not wrapping.
        let topology = Topology::new((-20, 20), (-15, 15), false, false).unwrap();
        let mut model = Model::new(
            gis_language(),
            &[nlogox.code().unwrap().as_str()],
            &Interface::default(),
            topology,
            0,
        )
        .unwrap();
        let missing: Vec<String> = model.unsupported().iter().map(|u| u.name.clone()).collect();
        assert!(missing.is_empty(), "the engine lacks {missing:?}");
        model.set_directory(&dir);
        model.run("record").unwrap();
        let ours = read(&dir.join("gis-recorded.txt"));
        let recorded = read(&gis_dir().join("gis-recorded.txt"));
        let mut lines = Vec::new();
        let mut problems = Vec::new();
        let mut used = vec![false; ours.len()];
        for (key, value) in &recorded {
            if KNOWN_DIFFERENCES.iter().any(|k| key.starts_with(k)) {
                lines.push(format!("{key}: not compared (a known difference)"));
                continue;
            }
            let found = ours
                .iter()
                .enumerate()
                .find(|(i, (k, _))| !used[*i] && k == key);
            match found {
                None => problems.push(format!("{key}: the engine wrote nothing")),
                Some((i, (_, v))) => {
                    used[i] = true;
                    match difference(value, v, tolerance(key), key) {
                        Some(d) => problems.push(d),
                        None => lines.push(format!("{key}: same")),
                    }
                }
            }
        }
        (lines, problems)
    });
    for line in &lines {
        println!("{line}");
    }
    assert!(
        problems.is_empty(),
        "{} keys differ: {problems:#?}",
        problems.len()
    );
    assert!(lines.len() > 100, "only {} keys", lines.len());
}
