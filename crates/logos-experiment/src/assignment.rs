//! Assignment packages: an instructor packages a model with its presets as one file, a
//! Logos assignment (`.lga`), that a student opens, works through and submits as a Logos
//! submission (`.lgs`).
//!
//! Both are zip files. An assignment holds `assignment.toml` (the title, the instructions, the
//! presets as parts in order, the model's file name and SHA-256), the model, its
//! `<model>.experiments.toml` with only the parts' presets, the `.nls` files the model includes,
//! the data files the instructor adds, and `logos.toml` with its data grants and Python
//! interpreter taken out. Opening it unpacks it into a new folder, an ordinary project folder
//! with `assignment.toml` beside the model. Nothing in it grants access or runs by itself.
//!
//! A submission holds `submission.toml` (the student, the time, the assignment's title and
//! model hash, and each part's experiment and results), each part's report, the experiment
//! settings (notes and answers), and each part's newest complete results folder without its
//! Parquet file. It leaves the model out: each run's record has the model's hash, which the
//! check compares with the assignment's.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::classroom::Preset;

/// The assignment's description inside the package and beside the unpacked model.
pub const ASSIGNMENT_FILE: &str = "assignment.toml";
/// The submission's description inside a submission.
pub const SUBMISSION_FILE: &str = "submission.toml";
/// The whole assignment with the student's answers in a submission, to read or print; the
/// check verifies the runs and records, not this page.
pub const DOCUMENT_FILE: &str = "assignment with answers.html";
/// The extensions, always shown with their names: "Logos assignment (*.lga)".
pub const ASSIGNMENT_EXTENSION: &str = "lga";
pub const SUBMISSION_EXTENSION: &str = "lgs";
/// The version of both formats. 2 adds parts where the student chooses the setting to
/// vary (a preset's `choices`) and the choice in a submission; format 1 is still read.
pub const FORMAT: i64 = 2;
/// The formats this Logos reads.
const READS: std::ops::RangeInclusive<i64> = 1..=FORMAT;

/// What `assignment.toml` says.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub title: String,
    pub instructions: String,
    /// The model's file name in the package; a path, so another model file can take its place.
    pub model: String,
    /// The SHA-256 of the model as packaged, and of it without its BehaviorSpace experiments
    /// ([`model_core_sha256`]), which the parts' experiments don't change.
    pub model_sha256: String,
    #[serde(default)]
    pub model_core_sha256: String,
    /// The presets students work through, in order.
    pub parts: Vec<String>,
    /// Who made the assignment: the instructor, their course and institution.
    #[serde(default)]
    pub author: String,
    /// Who the model is by and its license, for a model that isn't the instructor's own.
    pub credit: String,
    /// When and with what it was made.
    pub made: String,
    pub made_with: String,
    /// Every file in the package but `assignment.toml`.
    pub files: Vec<String>,
    /// Whether students see Logos's own settings (workers, design, analysis, the engine) on a
    /// part's pages; off unless the instructor turns it on.
    #[serde(default)]
    pub students_change_logos_settings: bool,
    /// Whether the assistant is turned off for the assignment: a model opened from it has
    /// no assistant, whatever the student's settings say; off unless the instructor turns it on.
    #[serde(default)]
    pub assistant_off: bool,
}

impl Manifest {
    pub fn to_toml(&self) -> String {
        let mut doc = DocumentMut::new();
        doc["format"] = value(FORMAT);
        doc["title"] = value(self.title.as_str());
        doc["instructions"] = value(self.instructions.as_str());
        doc["model"] = value(self.model.as_str());
        doc["model_sha256"] = value(self.model_sha256.as_str());
        doc["model_core_sha256"] = value(self.model_core_sha256.as_str());
        doc["parts"] = value(strings(&self.parts));
        if !self.author.is_empty() {
            doc["author"] = value(self.author.as_str());
        }
        if !self.credit.is_empty() {
            doc["credit"] = value(self.credit.as_str());
        }
        doc["made"] = value(self.made.as_str());
        doc["made_with"] = value(self.made_with.as_str());
        doc["files"] = value(strings(&self.files));
        if self.students_change_logos_settings {
            doc["students_change_logos_settings"] = value(true);
        }
        if self.assistant_off {
            doc["assistant_off"] = value(true);
        }
        doc.to_string()
    }

    pub fn from_toml(text: &str) -> Result<Manifest, String> {
        let doc: DocumentMut = text
            .parse()
            .map_err(|e| format!("{ASSIGNMENT_FILE}: {e}"))?;
        let format = doc.get("format").and_then(Item::as_integer).unwrap_or(0);
        if !READS.contains(&format) {
            return Err(format!(
                "this assignment is of format {format}; this Logos reads format {FORMAT}"
            ));
        }
        let s = |k: &str| doc.get(k).and_then(Item::as_str).unwrap_or("").to_owned();
        let list = |k: &str| {
            doc.get(k)
                .and_then(Item::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        let m = Manifest {
            title: s("title"),
            instructions: s("instructions"),
            model: s("model"),
            model_sha256: s("model_sha256"),
            model_core_sha256: s("model_core_sha256"),
            parts: list("parts"),
            author: s("author"),
            credit: s("credit"),
            made: s("made"),
            made_with: s("made_with"),
            files: list("files"),
            students_change_logos_settings: doc
                .get("students_change_logos_settings")
                .and_then(Item::as_bool)
                .unwrap_or(false),
            assistant_off: doc
                .get("assistant_off")
                .and_then(Item::as_bool)
                .unwrap_or(false),
        };
        if m.model.is_empty() || !inside(&m.model) {
            return Err(format!(
                "{ASSIGNMENT_FILE} names no model file in the package"
            ));
        }
        Ok(m)
    }

    /// The manifest beside an unpacked model, when the folder holds an assignment.
    pub fn beside(model: &Path) -> Option<Manifest> {
        let text = std::fs::read_to_string(model.parent()?.join(ASSIGNMENT_FILE)).ok()?;
        Manifest::from_toml(&text).ok()
    }
}

/// The SHA-256 of a model's text without its BehaviorSpace experiments, and without
/// whitespace, so the space an inserted section brings doesn't count. A student's parts add
/// experiments to the model, so this is what says the model is otherwise the one the assignment
/// packaged: its code, interface and info (a change of whitespace alone doesn't show). The
/// experiments are checked against the presets instead.
pub fn model_core_sha256(text: &str) -> String {
    let span = logos_nlogox::Nlogox::parse(text.to_owned())
        .ok()
        .and_then(|n| n.section("experiments").map(|e| e.span.clone()));
    let core: String = match span {
        Some(r) => format!("{}{}", &text[..r.start], &text[r.end..]),
        None => text.to_owned(),
    }
    .chars()
    .filter(|c| !c.is_whitespace())
    .collect();
    sha256_hex(core.as_bytes())
}

/// The SHA-256 of a model's code alone, without whitespace: what a snapshot of an observation
/// part is checked against, since the student changes the interface's values as they run it
/// (the snapshot records those).
pub fn model_code_sha256(text: &str) -> String {
    let code = logos_nlogox::Nlogox::parse(text.to_owned())
        .ok()
        .and_then(|n| n.code().ok())
        .unwrap_or_default();
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    sha256_hex(code.as_bytes())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn strings(items: &[String]) -> Array {
    let mut a = Array::new();
    for s in items {
        a.push(s.as_str());
    }
    a
}

/// Whether `name` is a relative path that stays inside its folder.
fn inside(name: &str) -> bool {
    let p = Path::new(name);
    !name.is_empty()
        && !name.contains('\\')
        && !p.is_absolute()
        && p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// What the instructor chooses for a package.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageSpec {
    pub title: String,
    pub instructions: String,
    /// Preset names, in the order students do them.
    pub parts: Vec<String>,
    /// Who made the assignment (see [`Manifest`]).
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub credit: String,
    /// Other files beside the model to include (data the model reads), relative to its folder.
    #[serde(default)]
    pub files: Vec<String>,
    /// Let students change Logos settings (see [`Manifest`]).
    #[serde(default)]
    pub students_change_logos_settings: bool,
    /// Turn the assistant off for the assignment (see [`Manifest`]).
    #[serde(default)]
    pub assistant_off: bool,
    /// Recorded runs of the model to include, each a folder beside it under `reference/` or `runs/` (the model's reference recording,
    /// a run kept in Logos), packed whole.
    #[serde(default)]
    pub runs: Vec<String>,
}

/// Every file under `dir`, relative to it with `/`, in name order; a link is refused.
fn files_in(dir: &Path, rel: &str, out: &mut Vec<String>) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let path = format!("{rel}/{name}");
        let t = e.file_type().map_err(|e| e.to_string())?;
        if t.is_symlink() {
            return Err(format!("{path} is a link, so it can't go in the package"));
        } else if t.is_dir() {
            files_in(&e.path(), &path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

/// The files of the recorded runs `runs` names (folders beside the model under `reference/` or `runs/`), relative to the model's
/// folder.
fn run_files(dir: &Path, runs: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for r in runs {
        let r = r.trim_end_matches('/');
        let top = r.split('/').next().unwrap_or_default();
        if !inside(r) || !matches!(top, "reference" | "runs") || r == top {
            return Err(format!(
                "{r} is not a recorded run (a folder under reference/ or runs/ beside the model)"
            ));
        }
        let full = dir.join(r);
        let meta = std::fs::symlink_metadata(&full).map_err(|e| format!("{r}: {e}"))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(format!("{r} is not a folder of its own"));
        }
        files_in(&full, r, &mut out)?;
    }
    Ok(out)
}

/// The `.nls` files a model's code includes (`__includes [ "a.nls" ]`).
fn includes(code: &str) -> Vec<String> {
    let lower = code.to_ascii_lowercase();
    let Some(at) = lower.find("__includes") else {
        return Vec::new();
    };
    let (Some(a), Some(b)) = (lower[at..].find('['), lower[at..].find(']')) else {
        return Vec::new();
    };
    if a > b {
        return Vec::new();
    }
    code[at + a + 1..at + b]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// `logos.toml` without anything that grants access or names a program on the instructor's
/// computer: `[data.access]`, `[python]`, `[secrets]`.
fn shareable_project(text: &str) -> Result<String, String> {
    let mut doc: DocumentMut = text.parse().map_err(|e| format!("logos.toml: {e}"))?;
    if let Some(data) = doc.get_mut("data").and_then(Item::as_table_mut) {
        data.remove("access");
        if data.is_empty() {
            doc.remove("data");
        }
    }
    doc.remove("python");
    doc.remove("secrets");
    Ok(doc.to_string())
}

/// Makes the package of the model at `model` (as saved on disk) and writes it to `out`.
pub fn make_package(
    model: &Path,
    spec: &PackageSpec,
    made_with: &str,
    out: &Path,
) -> Result<Manifest, String> {
    let dir = model.parent().unwrap_or(Path::new("."));
    let model_name = model
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or("the model has no file name")?;
    let stem = model
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if spec.title.trim().is_empty() {
        return Err("give the assignment a title".into());
    }
    if spec.parts.is_empty() {
        return Err("choose at least one preset as a part of the assignment".into());
    }
    let model_bytes = std::fs::read(model).map_err(|e| format!("{}: {e}", model.display()))?;
    let settings_name = format!("{stem}.experiments.toml");
    let settings: DocumentMut = std::fs::read_to_string(dir.join(&settings_name))
        .unwrap_or_default()
        .parse()
        .map_err(|e| format!("{settings_name}: {e}"))?;
    // Only the parts' presets go: not the instructor's own experiments, notes or unlocks.
    let mut shared = DocumentMut::new();
    shared["format"] = value(1);
    for part in &spec.parts {
        let mut p = Preset::get(&settings, part)
            .ok_or_else(|| format!("the model's settings have no preset named {part}"))?;
        // The answer key stays with the instructor: students unpack this file.
        p.keys.clear();
        p.to_doc(&mut shared);
    }
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    files.insert(model_name.clone(), model_bytes.clone());
    files.insert(settings_name.clone(), shared.to_string().into_bytes());
    let code = logos_nlogox::Nlogox::parse(String::from_utf8_lossy(&model_bytes).into_owned())
        .ok()
        .and_then(|n| n.code().ok())
        .unwrap_or_default();
    for name in includes(&code)
        .into_iter()
        .chain(spec.files.iter().cloned())
        .chain(run_files(dir, &spec.runs)?)
        .chain(
            // The model's data folder and notices go by themselves: a student's copy needs them to load.
            logos_nlogox::companions::of(dir)
                .files
                .into_iter()
                .filter(|f| f != "logos.toml"),
        )
    {
        if !inside(&name) {
            return Err(format!("{name} is outside the model's folder"));
        }
        // The settings file in the package holds the parts' presets, never the whole file.
        if name == settings_name {
            continue;
        }
        let bytes = std::fs::read(dir.join(&name)).map_err(|e| format!("{name}: {e}"))?;
        files.insert(name, bytes);
    }
    if let Ok(text) = std::fs::read_to_string(dir.join("logos.toml")) {
        files.insert("logos.toml".into(), shareable_project(&text)?.into_bytes());
    }
    let manifest = Manifest {
        title: spec.title.trim().to_owned(),
        instructions: spec.instructions.trim().to_owned(),
        model: model_name,
        model_sha256: sha256_hex(&model_bytes),
        model_core_sha256: model_core_sha256(&String::from_utf8_lossy(&model_bytes)),
        parts: spec.parts.clone(),
        author: spec.author.trim().to_owned(),
        credit: spec.credit.trim().to_owned(),
        made: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        made_with: made_with.to_owned(),
        files: files.keys().cloned().collect(),
        students_change_logos_settings: spec.students_change_logos_settings,
        assistant_off: spec.assistant_off,
    };
    files.insert(ASSIGNMENT_FILE.into(), manifest.to_toml().into_bytes());
    write_zip(out, &files)?;
    Ok(manifest)
}

/// Writes `files` (name to bytes) as a zip at `out`, through a temporary file.
///
/// Every file passes `logos_nlogox::outbound::scrub` first: this is the
/// one place an assignment or a submission is written, so no answer key can leave in either;
/// when a file cannot be cleared nothing is written.
pub fn write_zip(out: &Path, files: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    let mut clean: BTreeMap<&str, std::borrow::Cow<'_, [u8]>> = BTreeMap::new();
    for (name, bytes) in files {
        clean.insert(name, logos_nlogox::outbound::scrub(name, bytes)?);
    }
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let tmp = out.with_extension("partial");
    {
        let f = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        let mut w = zip::ZipWriter::new(f);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in &clean {
            w.start_file(*name, options).map_err(|e| e.to_string())?;
            w.write_all(bytes).map_err(|e| e.to_string())?;
        }
        w.finish().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, out).map_err(|e| format!("{}: {e}", out.display()))
}

/// Reads every file of a zip, refusing one whose names leave it.
pub fn read_zip(file: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut out = BTreeMap::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        if entry.enclosed_name().is_none() || !inside(&name) {
            return Err(format!(
                "{} holds a file outside itself: {name}",
                file.display()
            ));
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        out.insert(name, bytes);
    }
    Ok(out)
}

/// An assignment unpacked: its folder, the model in it, and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Unpacked {
    pub folder: PathBuf,
    pub model: PathBuf,
    pub manifest: Manifest,
    /// Whether the folder was there already from an earlier opening of the same assignment.
    pub reopened: bool,
}

/// Unpacks the assignment `lga` into a new folder beside it, named after the file
/// (`Patch Choice.lga` into `Patch Choice/`). A folder of that name holding the same assignment
/// (same title and model hash) is opened again as it is; any other gets ` 2`, ` 3`, ... Nothing
/// is written over.
pub fn open_package(lga: &Path) -> Result<Unpacked, String> {
    let files = read_zip(lga)?;
    let manifest = Manifest::from_toml(&String::from_utf8_lossy(
        files.get(ASSIGNMENT_FILE).ok_or_else(|| {
            format!(
                "{} isn't a Logos assignment: it has no {ASSIGNMENT_FILE}",
                lga.display()
            )
        })?,
    ))?;
    let model_bytes = files
        .get(&manifest.model)
        .ok_or_else(|| format!("the assignment has no {}", manifest.model))?;
    if sha256_hex(model_bytes) != manifest.model_sha256 {
        return Err(format!(
            "the model in {} isn't the one the assignment was made with (its SHA-256 differs)",
            lga.display()
        ));
    }
    let parent = lga.parent().unwrap_or(Path::new("."));
    let stem = lga
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "assignment".into());
    for n in 1.. {
        let folder = if n == 1 {
            parent.join(&stem)
        } else {
            parent.join(format!("{stem} {n}"))
        };
        if folder.exists() {
            if Manifest::beside(&folder.join(&manifest.model)).is_some_and(|m| {
                m.title == manifest.title && m.model_sha256 == manifest.model_sha256
            }) {
                return Ok(Unpacked {
                    model: folder.join(&manifest.model),
                    folder,
                    manifest,
                    reopened: true,
                });
            }
            continue;
        }
        for (name, bytes) in &files {
            let path = folder.join(name);
            if let Some(p) = path.parent() {
                std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
            }
            std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        return Ok(Unpacked {
            model: folder.join(&manifest.model),
            folder,
            manifest,
            reopened: false,
        });
    }
    unreachable!()
}

/// One part as a submission records it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmittedPart {
    pub part: String,
    /// The experiment made from the part's preset, and its results folder in the submission.
    pub experiment: String,
    pub results: String,
    pub runs: u64,
    /// In a part where the student chooses, the setting they chose to vary.
    #[serde(default)]
    pub chosen: Option<String>,
}

/// What `submission.toml` says.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmissionManifest {
    pub student: String,
    pub submitted: String,
    pub made_with: String,
    pub assignment: String,
    pub model_sha256: String,
    pub parts: Vec<SubmittedPart>,
    /// The assignment had the assistant turned off, and how many assistant chats about the
    /// student's copy of it Logos found when it was submitted (none, unless one got round it).
    #[serde(default)]
    pub assistant_off: bool,
    #[serde(default)]
    pub assistant_chats: u64,
}

impl SubmissionManifest {
    pub fn to_toml(&self) -> String {
        let mut doc = DocumentMut::new();
        doc["format"] = value(FORMAT);
        doc["student"] = value(self.student.as_str());
        doc["submitted"] = value(self.submitted.as_str());
        doc["made_with"] = value(self.made_with.as_str());
        doc["assignment"] = value(self.assignment.as_str());
        doc["model_sha256"] = value(self.model_sha256.as_str());
        if self.assistant_off {
            doc["assistant_off"] = value(true);
            doc["assistant_chats"] = value(self.assistant_chats as i64);
        }
        let mut parts = toml_edit::ArrayOfTables::new();
        for p in &self.parts {
            let mut t = Table::new();
            t["part"] = value(p.part.as_str());
            t["experiment"] = value(p.experiment.as_str());
            t["results"] = value(p.results.as_str());
            t["runs"] = value(p.runs as i64);
            if let Some(c) = &p.chosen {
                t["chosen"] = value(c.as_str());
            }
            parts.push(t);
        }
        doc["parts"] = Item::ArrayOfTables(parts);
        doc.to_string()
    }

    pub fn from_toml(text: &str) -> Result<SubmissionManifest, String> {
        let doc: DocumentMut = text
            .parse()
            .map_err(|e| format!("{SUBMISSION_FILE}: {e}"))?;
        if !doc
            .get("format")
            .and_then(Item::as_integer)
            .is_some_and(|f| READS.contains(&f))
        {
            return Err(format!(
                "{SUBMISSION_FILE} is of a format this Logos doesn't read"
            ));
        }
        let s = |k: &str| doc.get(k).and_then(Item::as_str).unwrap_or("").to_owned();
        let parts = match doc.get("parts") {
            Some(Item::ArrayOfTables(a)) => a
                .iter()
                .map(|t| SubmittedPart {
                    part: t.get("part").and_then(Item::as_str).unwrap_or("").into(),
                    experiment: t
                        .get("experiment")
                        .and_then(Item::as_str)
                        .unwrap_or("")
                        .into(),
                    results: t.get("results").and_then(Item::as_str).unwrap_or("").into(),
                    runs: t.get("runs").and_then(Item::as_integer).unwrap_or(0).max(0) as u64,
                    chosen: t.get("chosen").and_then(Item::as_str).map(str::to_owned),
                })
                .collect(),
            _ => Vec::new(),
        };
        Ok(SubmissionManifest {
            student: s("student"),
            submitted: s("submitted"),
            made_with: s("made_with"),
            assignment: s("assignment"),
            model_sha256: s("model_sha256"),
            parts,
            assistant_off: doc
                .get("assistant_off")
                .and_then(Item::as_bool)
                .unwrap_or(false),
            assistant_chats: doc
                .get("assistant_chats")
                .and_then(Item::as_integer)
                .unwrap_or(0)
                .max(0) as u64,
        })
    }
}

/// The files of a results folder a submission carries: the record, each run with its seed
/// and provenance, the table, the assignment record and the pictures the part asked for;
/// not the Parquet file.
pub fn results_files(dir: &Path, prefix: &str) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    let mut add = |rel: &str| -> Result<(), String> {
        let p = dir.join(rel);
        if p.is_file() {
            let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            out.insert(format!("{prefix}/{rel}"), bytes);
        }
        Ok(())
    };
    add(crate::results::EXPERIMENT_FILE)?;
    add("table.csv")?;
    add(crate::classroom::ASSIGNMENT_FILE)?;
    let runs = dir.join(crate::results::RUNS_DIR);
    if let Ok(entries) = std::fs::read_dir(&runs) {
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".json"))
            .collect();
        names.sort();
        for n in names {
            add(&format!("{}/{n}", crate::results::RUNS_DIR))?;
        }
    }
    let pictures: Vec<crate::classroom::Snapshot> =
        std::fs::read(dir.join(crate::classroom::PICTURES_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
    if !pictures.is_empty() {
        add(crate::classroom::PICTURES_FILE)?;
        for s in &pictures {
            // Only a file in the pictures folder, whatever the list says.
            let name = Path::new(&s.picture)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !name.is_empty() {
                add(&format!("{}/{name}", crate::classroom::PICTURES_DIR))?;
            }
        }
    }
    Ok(out)
}

/// What checking one part of a submission found.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartCheck {
    pub part: String,
    pub experiment: String,
    pub runs: usize,
    /// Runs whose recorded model hash is the assignment's, and those with another or none.
    pub unmodified_runs: usize,
    pub other_model_runs: Vec<u64>,
    /// Where the runs deviated from the part's preset, as lines.
    pub deviations: Vec<String>,
    /// In a part where the student chooses, the setting they chose to vary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen: Option<String>,
    /// The answers to the questions the instructor's preset has a key for, marked against it;
    /// empty when it has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<crate::classroom::MarkedAnswer>,
}

/// A submission read and checked against the assignment's model hash: who, when, each part's
/// runs and whether they came from the unmodified model, and where they deviated.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmissionCheck {
    pub manifest: SubmissionManifest,
    /// Whether the submission names the same model hash as the assignment checked against.
    pub same_assignment: bool,
    pub parts: Vec<PartCheck>,
    /// The reports in the submission, by file name.
    pub reports: Vec<String>,
    /// Whether it holds the whole assignment with the answers ([`DOCUMENT_FILE`]).
    pub document: bool,
}

/// Reads the submission `files` and checks each part's runs against the assignment's model:
/// `model_sha256`, its file's hash, and `core_sha256`, its hash without experiments
/// ([`model_core_sha256`]), which the part's assignment record keeps from when the runs
/// started.
pub fn check_submission(
    files: &BTreeMap<String, Vec<u8>>,
    model_sha256: &str,
    core_sha256: &str,
) -> Result<SubmissionCheck, String> {
    let manifest = SubmissionManifest::from_toml(&String::from_utf8_lossy(
        files
            .get(SUBMISSION_FILE)
            .ok_or_else(|| format!("this isn't a Logos submission: it has no {SUBMISSION_FILE}"))?,
    ))?;
    let mut parts = Vec::new();
    for p in &manifest.parts {
        let prefix = format!("{}/{}/", p.results, crate::results::RUNS_DIR);
        let mut check = PartCheck {
            part: p.part.clone(),
            experiment: p.experiment.clone(),
            chosen: p.chosen.clone(),
            ..PartCheck::default()
        };
        let record = files
            .get(&format!(
                "{}/{}",
                p.results,
                crate::classroom::ASSIGNMENT_FILE
            ))
            .and_then(|b| serde_json::from_slice::<crate::classroom::AssignmentRecord>(b).ok());
        let core_matches = !core_sha256.is_empty()
            && record.as_ref().and_then(|r| r.model_core_sha256.as_deref()) == Some(core_sha256);
        for (name, bytes) in files.range(prefix.clone()..) {
            if !name.starts_with(&prefix) {
                break;
            }
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) else {
                continue;
            };
            check.runs += 1;
            let run = v["record"]["runNumber"].as_u64().unwrap_or(0);
            let hash = v["record"]["provenance"]["files"]
                .as_array()
                .and_then(|fs| fs.iter().find(|f| f["role"] == "model"))
                .and_then(|f| f["sha256"].as_str());
            if hash == Some(model_sha256) || core_matches {
                check.unmodified_runs += 1;
            } else {
                check.other_model_runs.push(run);
            }
        }
        if let Some(r) = &record {
            check.deviations = r.lines();
        }
        parts.push(check);
    }
    Ok(SubmissionCheck {
        same_assignment: manifest.model_sha256 == model_sha256,
        reports: files
            .keys()
            .filter(|n| !n.contains('/') && (n.ends_with(".html") || n.ends_with(".md")))
            .filter(|n| n.as_str() != DOCUMENT_FILE)
            .cloned()
            .collect(),
        document: files.contains_key(DOCUMENT_FILE),
        manifest,
        parts,
    })
}

#[cfg(test)]
mod tests;
