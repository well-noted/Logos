//! Building the packages: what goes in ([`plan`]), and where each file goes in each
//! form ([`place`], [`write`]).
//!
//! Form A, CoMSES's layout: `code/` (the model, the files it includes, the LLM bridge's
//! module and settings, the project's code and settings files, `logos.toml`, the experiments
//! file and the ODD's data), `data/` (the inputs `logos.toml` lists, with their dictionaries),
//! `docs/` (`README.md`, the ODD as Markdown, the Info tab; CoMSES's `docs` takes Markdown,
//! PDF, plain text, RTF and ODT), `results/` (each chosen experiment's results folder, with its
//! recorded replies in the reply format's folder form, the RO-Crate of the runs and
//! `manifest-sha256.txt`), and the metadata files at the root. Not a BagIt bag: CoMSES makes
//! its own.
//!
//! Form B, an RO-Crate: `ro-crate-metadata.json` at the root describing every file;
//! `model/` holds the project's files at their own paths, so the model runs from there as it
//! is; then `docs/`, `results/` and the metadata files as in form A. [`comses_from_crate`]
//! turns it into form A for CoMSES.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use logos_experiment::provenance::{hash_file, hash_for_role};
use logos_experiment::replies;
use logos_experiment::results::{EXPERIMENT_FILE, RUNS_DIR, ResultsDir};
use logos_project::{PROJECT_FILE, Project, Role};
use schemars::JsonSchema;
use serde::Serialize;

use crate::describe::Description;
use crate::{meta, protected, rocrate};

/// The manifest of every file's SHA-256, in the format `sha256sum -c` reads.
pub const MANIFEST_FILE: &str = "manifest-sha256.txt";
pub const README_FILE: &str = "README.md";
pub const ODD_FILE: &str = "ODD.md";
pub const INFO_FILE: &str = "info.md";

/// Which package: CoMSES's layout (A) or an RO-Crate (B).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    Comses,
    RoCrate,
}

impl Layout {
    /// How a package's folder name ends.
    pub fn suffix(self) -> &'static str {
        match self {
            Layout::Comses => "comses",
            Layout::RoCrate => "ro-crate",
        }
    }
}

/// What a file is in the package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The model and the files that make it run.
    Code,
    /// An input the model reads.
    Input,
    /// Documentation.
    Doc,
    /// One of the results.
    Result,
    /// A file of a recorded run of the model (`reference/...`, `runs/...` beside it): placed with the model's files.
    Run,
}

#[derive(Debug, Clone)]
pub enum Source {
    File(PathBuf),
    Text(String),
}

/// A file to put in a package. `path` is its path in the project for code and inputs, its
/// name for documentation, and `EXPERIMENT/PATH` for results.
#[derive(Debug, Clone)]
pub struct PlanFile {
    pub part: Part,
    pub path: String,
    pub source: Source,
}

/// Where a file goes in a package.
pub fn place(layout: Layout, part: Part, path: &str) -> String {
    match (layout, part) {
        (Layout::Comses, Part::Code) => format!("code/{path}"),
        (Layout::Comses, Part::Input) => {
            format!("data/{}", path.strip_prefix("data/").unwrap_or(path))
        }
        (Layout::RoCrate, Part::Code | Part::Input | Part::Run) => format!("model/{path}"),
        (Layout::Comses, Part::Run) => format!("data/{path}"),
        (_, Part::Doc) => format!("docs/{path}"),
        (_, Part::Result) => format!("results/{path}"),
    }
}

/// A path that stays inside the folder it is relative to.
fn portable(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains(':')
        && Path::new(path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

/// What goes in, and what the person should know about it.
#[derive(Debug, Default)]
pub struct Plan {
    pub files: Vec<PlanFile>,
    pub warnings: Vec<String>,
    /// The results folders' names in the package, in order.
    pub experiments: Vec<String>,
    /// The recorded runs of the model in the package, in order.
    pub runs: Vec<PlanRun>,
    /// The folder whose datasets the egress scan reads (the project's, or for a package made from another package the project
    /// it was made from, else that package's own `model/`): [`write`] refuses a withdrawn, restricted, unreviewed or unpermitted
    /// community-controlled dataset, fails on any raw value of a protected one and on any file it cannot scan, and writes the
    /// datasets' provenance list when a dataset is protected. [`write`] refuses a plan without one.
    pub model_dir: Option<PathBuf>,
    /// Folders under `model_dir` that are not the model's (the package a CoMSES package is made from): their copies of the data
    /// are not datasets of the model. This package's folder and the folder it is written in are left out too.
    pub excluded: Vec<PathBuf>,
}

/// A recorded run in a package: its folder in the project (`reference/...` or `runs/...` beside the model, with `/`), what it is
/// called, when it was kept (none for the model's reference recording), a sentence on its settings, seed and steps, and the stamp of
/// the model it was made from.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanRun {
    pub folder: String,
    pub name: String,
    pub created: Option<String>,
    pub description: String,
    pub model_sha256: Option<String>,
    /// The stamp's version (1 when the run says none).
    pub stamp: u64,
}

fn setting_words(settings: &serde_json::Map<String, serde_json::Value>) -> String {
    let words: Vec<String> = settings
        .iter()
        .map(|(k, v)| match v {
            serde_json::Value::String(t) => format!("{k} \"{t}\""),
            other => format!("{k} {other}"),
        })
        .collect();
    words.join(", ")
}

/// What a run folder is, from its `recording.json` and (a kept run's) `run.toml`.
fn plan_run(folder: &str, dir: &Path) -> Option<PlanRun> {
    let rec: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("recording.json")).ok()?).ok()?;
    let toml: Option<toml_edit::DocumentMut> = std::fs::read_to_string(dir.join("run.toml"))
        .ok()
        .and_then(|t| t.parse().ok());
    let s = |k: &str| {
        toml.as_ref()
            .and_then(|d| d.get(k))
            .and_then(|i| i.as_str())
            .map(str::to_owned)
    };
    let name = s("name")
        .or_else(|| rec["label"].as_str().map(str::to_owned))
        .unwrap_or_else(|| folder.to_owned());
    let settings = rec["settings"].as_object().cloned().unwrap_or_default();
    let kind = if toml.is_some() {
        "A run of the model kept in Logos: made again from its seed and settings, it ended as the run the person watched"
    } else {
        "The model's reference recording, which the 3D view compares a live run with"
    };
    let mut description = format!("{kind}. ");
    if let Some(seed) = rec["seed"].as_i64() {
        description.push_str(&format!("Random seed {seed}; "));
    }
    description.push_str(&format!(
        "{} steps of go after setup",
        rec["steps"].as_u64().unwrap_or(0)
    ));
    if !settings.is_empty() {
        description.push_str(&format!(", with {}", setting_words(&settings)));
    }
    description.push('.');
    Some(PlanRun {
        folder: folder.to_owned(),
        name,
        created: s("created"),
        description,
        model_sha256: s("model_sha256").or_else(|| rec["model_sha256"].as_str().map(str::to_owned)),
        stamp: toml
            .as_ref()
            .and_then(|d| d.get("stamp"))
            .and_then(|i| i.as_integer())
            .map(|n| n as u64)
            .or_else(|| rec["stamp"].as_u64())
            .unwrap_or(1),
    })
}

impl Plan {
    fn add(&mut self, part: Part, path: &str, source: Source) {
        // The packager's ledger folder stays with the model: nothing under a `.logos` folder goes into a package.
        if path.split('/').any(|c| c == protected::OWN_LEDGER_DIR) {
            return;
        }
        if !self.files.iter().any(|f| f.part == part && f.path == path) {
            self.files.push(PlanFile {
                part,
                path: path.to_owned(),
                source,
            });
        }
    }

    /// Adds a file of the project, if it is there and inside the project folder.
    fn project_file(&mut self, dir: &Path, part: Part, path: &str) {
        if !portable(path) {
            self.warnings.push(format!(
                "{path} is outside the project folder, so it isn't in the package"
            ));
            return;
        }
        let full = dir.join(path);
        if full.is_file() {
            self.add(part, path, Source::File(full));
        } else {
            self.warnings
                .push(format!("{path} wasn't found, so it isn't in the package"));
        }
    }
}

/// Every file under `dir`, relative to it with `/`, in name order.
fn walk(dir: &Path) -> Vec<String> {
    fn go(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                go(base, &p, out);
            } else if let Ok(rel) = p.strip_prefix(base) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    go(dir, dir, &mut out);
    out
}

/// What goes into the packages of `project`: the model and its files, its ODD and Info tab,
/// and `results` (results folders). Recorded replies are exported in their folder form into
/// `staging`, with `secrets` removed wherever they appear.
pub fn plan(
    project: &Project,
    d: &Description,
    results: &[PathBuf],
    staging: &Path,
    secrets: &[(String, String)],
    runs: &[String],
) -> Result<Plan, String> {
    let dir = project.dir();
    let mut plan = Plan {
        model_dir: Some(dir.to_path_buf()),
        ..Plan::default()
    };
    let model = project.model().map_err(|e| e.to_string())?;
    let model_path = dir.join(&model);
    let text = std::fs::read_to_string(&model_path)
        .map_err(|e| format!("cannot read {}: {e}", model_path.display()))?;
    let parsed = logos_nlogox::Nlogox::parse(text)
        .map_err(|e| format!("{model} is not a model file NetLogo 7 can read: {e}"))?;
    let code = parsed.code().unwrap_or_default();
    let structure = logos_syntax::structure_of([code.as_str()]);

    // The code: the model and what it needs to run, and Logos's files for it.
    plan.project_file(dir, Part::Code, &model);
    let model_dir = Path::new(&model)
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|p| !p.is_empty());
    let beside = |name: &str| match &model_dir {
        Some(m) => format!("{m}/{name}"),
        None => name.to_owned(),
    };
    for include in &structure.includes {
        let path = beside(include);
        plan.project_file(dir, Part::Code, &path);
        if Path::new(include)
            .file_name()
            .is_some_and(|n| n == logos_llm::bridge::NLS_FILE)
        {
            for extra in [
                logos_llm::bridge::MODULE_FILE,
                logos_llm::bridge::SETTINGS_FILE,
            ] {
                plan.project_file(dir, Part::Code, &beside(extra));
            }
        }
    }
    // A landscape model's `logos.toml` names no model: the package's copy does, so it opens as a project.
    let on_disk = std::fs::read_to_string(dir.join(PROJECT_FILE)).unwrap_or_default();
    let names_model = on_disk
        .parse::<toml_edit::DocumentMut>()
        .is_ok_and(|d| d.get("project").and_then(|p| p.get("model")).is_some());
    plan.add(
        Part::Code,
        PROJECT_FILE,
        if names_model {
            Source::File(dir.join(PROJECT_FILE))
        } else {
            Source::Text(project.to_toml())
        },
    );
    let files = project.files().map_err(|e| e.to_string())?;
    for f in &files {
        match f.role {
            Role::Code | Role::Config => plan.project_file(dir, Part::Code, &f.path),
            Role::Input => plan.project_file(dir, Part::Input, &f.path),
            Role::Output => {}
        }
        if let Some(dict) = &f.dictionary {
            plan.project_file(dir, Part::Input, dict);
        }
    }
    // The model's data folder and notices: what a person added, a landscape's layers and their dictionaries.
    for f in logos_nlogox::companions::of(dir).files {
        if f != PROJECT_FILE && !plan.files.iter().any(|p| p.path == f) {
            plan.project_file(dir, Part::Input, &f);
        }
    }
    let uses_python = d.extensions.iter().any(|e| e == "py");
    match project
        .python()
        .map_err(|e| e.to_string())?
        .and_then(|p| p.requirements)
    {
        Some(r) => plan.project_file(dir, Part::Code, &r),
        None if uses_python => plan.warnings.push(
            "The model uses Python (the py extension) but logos.toml names no requirements \
             file ([python] requirements), so a reader can't tell which packages it needs"
                .into(),
        ),
        None => {}
    }
    let stem = Path::new(&model)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    for name in [
        format!("{stem}.experiments.toml"),
        logos_project::odd::file_for(Path::new(&model))
            .to_string_lossy()
            .replace('\\', "/"),
    ] {
        let path = beside(&name);
        if dir.join(&path).is_file() {
            plan.add(Part::Code, &path, Source::File(dir.join(&path)));
        }
    }
    for chart in logos_project::flow::charts::list(&model_path) {
        let path = beside(&chart.file);
        if dir.join(&path).is_file() {
            plan.add(Part::Code, &path, Source::File(dir.join(&path)));
        }
    }

    // The recorded runs: the model's reference recordings (`reference/` beside it) always, and the kept runs (`runs/<name>/`) chosen.
    let mut run_folders: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir.join(beside("reference"))) {
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        run_folders.extend(names.into_iter().map(|n| format!("reference/{n}")));
    }
    for r in runs {
        let r = r.trim_end_matches('/');
        let parts: Vec<&str> = r.split('/').collect();
        let ok = portable(r) && parts.len() == 2 && parts[0] == "runs";
        if !ok {
            plan.warnings.push(format!(
                "{r} is not a kept run (a folder under runs/), so it isn't in the package"
            ));
        } else if !dir.join(beside(r)).join("run.toml").is_file() {
            plan.warnings
                .push(format!("{r} wasn't found, so it isn't in the package"));
        } else if !run_folders.iter().any(|f| f == r) {
            run_folders.push(r.to_owned());
        }
    }
    for folder in run_folders {
        let path = beside(&folder);
        let full = dir.join(&path);
        if std::fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_symlink()) {
            plan.warnings
                .push(format!("{path} is a link, so it isn't in the package"));
            continue;
        }
        let files = walk(&full);
        if files.is_empty() {
            continue;
        }
        for f in &files {
            plan.add(
                Part::Run,
                &format!("{path}/{f}"),
                Source::File(full.join(f)),
            );
        }
        if let Some(r) = plan_run(&path, &full) {
            plan.runs.push(r);
        }
    }

    // The documentation: the ODD as Markdown and the Info tab. README.md is written per form.
    match logos_project::odd::OddDoc::load(&model_path)? {
        Some(doc) => {
            let unchecked = doc
                .elements
                .iter()
                .filter(|e| e.state == logos_project::odd::State::Drafted || e.is_stale())
                .count();
            if unchecked > 0 {
                plan.warnings.push(format!(
                    "{unchecked} of the ODD's {} elements are drafted by Logos or changed since \
                     they were checked; docs/{ODD_FILE} says which",
                    doc.elements.len()
                ));
            }
            plan.add(
                Part::Doc,
                ODD_FILE,
                Source::Text(logos_project::odd::markdown(&doc, &d.title)),
            );
        }
        None => plan.warnings.push(
            "The model has no ODD yet (CoMSES's reviewers expect one); write it in Logos and \
             package again"
                .into(),
        ),
    }
    let info = parsed.info().unwrap_or_default();
    if !info.trim().is_empty() {
        plan.add(Part::Doc, INFO_FILE, Source::Text(info));
    }

    // The results: each folder as it is, with recorded replies in the reply format's folder
    // form (calls scrubbed of secrets) instead of the raw `llm/` folder.
    for r in results {
        let opened = ResultsDir::open(r).map_err(|e| e.to_string())?;
        let mut name = r
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| opened.meta.experiment.clone());
        let base = name.clone();
        let mut i = 2;
        while plan.experiments.contains(&name) {
            name = format!("{base}-{i}");
            i += 1;
        }
        if let Some(p) = &opened.meta.provenance {
            let changed: Vec<&str> = p
                .files
                .iter()
                .filter(|f| {
                    let now = hash_for_role(&f.role, &opened.meta.project.join(&f.path)).ok();
                    f.sha256.is_some() && now != f.sha256
                })
                .map(|f| f.path.as_str())
                .collect();
            if !changed.is_empty() {
                plan.warnings.push(format!(
                    "{name} was made from other versions of {} than the package holds; its \
                     RO-Crate names the versions the runs read by their hashes",
                    changed.join(", ")
                ));
            }
        } else {
            plan.warnings.push(format!(
                "{name} has no record of its files' hashes, so its runs can't be tied to the \
                 package's model"
            ));
        }
        let recorded = !logos_llm::Store::new(r).runs().is_empty();
        let mut skip: Vec<String> = vec!["llm/".into()];
        if recorded {
            let out = staging.join(&name);
            let options = replies::ExportOptions {
                with_model: false,
                folder: true,
                license: d.results_license.clone(),
                authors: d
                    .authors
                    .iter()
                    .map(|a| replies::Person {
                        name: a.name.clone(),
                        orcid: a.orcid.clone(),
                    })
                    .collect(),
                secrets: secrets.to_vec(),
            };
            replies::export(r, &out, &options)?;
            for f in walk(&out) {
                plan.add(
                    Part::Result,
                    &format!("{name}/{f}"),
                    Source::File(out.join(&f)),
                );
            }
            skip.push(EXPERIMENT_FILE.into());
            skip.push(format!("{RUNS_DIR}/"));
        }
        for f in walk(r) {
            if skip
                .iter()
                .any(|s| f == *s || (s.ends_with('/') && f.starts_with(s.as_str())))
            {
                continue;
            }
            plan.add(
                Part::Result,
                &format!("{name}/{f}"),
                Source::File(r.join(&f)),
            );
        }
        plan.experiments.push(name);
    }
    if results.is_empty() {
        plan.warnings.push(
            "No results were chosen, so the package has no evidence of runs; choose the \
             experiments' results to include"
                .into(),
        );
    }
    Ok(plan)
}

/// A file as written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Written {
    /// Its path in the package, with `/`.
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}

/// A package as written.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub layout: Layout,
    pub dir: PathBuf,
    pub files: Vec<Written>,
    pub bytes: u64,
}

/// The one place a package file is written, so the writer guard is here: an instructor's answer
/// keys never go into a package (`logos_nlogox::outbound`), and a file that cannot be cleared
/// stops the package.
fn put(dir: &Path, path: &str, bytes: &[u8]) -> Result<Written, String> {
    let bytes = &*logos_nlogox::outbound::scrub(path, bytes)?;
    let full = dir.join(path);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&full, bytes).map_err(|e| format!("{}: {e}", full.display()))?;
    Ok(Written {
        path: path.to_owned(),
        sha256: crate::sha256(bytes),
        bytes: bytes.len() as u64,
    })
}

/// Writes `plan` as a package in `layout` into `dir`, which must be empty or not exist.
///
/// Protected data: when the plan names its folder, a withdrawn, restricted or unpermitted
/// community-controlled dataset refuses the package before anything is written, every text file is scanned for the raw values
/// of the protected datasets before it is written, and a hit fails the package (naming the file, line, rule and column, never the
/// value) and removes what was written. The datasets' provenance is [`DATASETS_FILE`] at the root.
pub fn write(layout: Layout, plan: &Plan, d: &Description, dir: &Path) -> Result<Package, String> {
    if std::fs::read_dir(dir).is_ok_and(|mut e| e.next().is_some()) {
        return Err(format!("{} isn't empty", dir.display()));
    }
    if plan.model_dir.is_none() {
        return Err(
            "the package has no model folder to check its protected data against, so it is not written".to_owned(),
        );
    }
    // Not this package's folder, nor the folder the packages go in (the other form's package, written first): their copies of
    // the data are not datasets of the model.
    let inputs = plan.model_dir.as_deref().map(|model_dir| {
        let mut excluded = plan.excluded.clone();
        excluded.push(dir.to_path_buf());
        if let Some(parent) = dir.parent().filter(|p| *p != model_dir) {
            excluded.push(parent.to_path_buf());
        }
        protected::ProtectedInputs::of_model_folder_excluding(model_dir, &excluded)
    });
    if let Some(i) = &inputs
        && !i.refusals().is_empty()
    {
        return Err(protected::refusal_text("The package", i.refusals()));
    }
    // A package of a model with protected or Indigenous inputs carries the land acknowledgement and the CARE
    // citation in its Info; pictures in it cannot be scanned, so this is what goes with them.
    if let (Some(i), Some(model_dir)) = (&inputs, plan.model_dir.as_deref())
        && i.needs_g4()
    {
        let g4 = protected::g4_findings(model_dir, &plan_info(plan));
        if !g4.is_empty() {
            return Err(protected::refusal_text("The package", &g4));
        }
    }
    let existed = dir.exists();
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut check = Check {
        inputs: inputs.as_ref(),
        found: Vec::new(),
    };
    let made = write_checked(layout, plan, d, dir, &mut check);
    let made = match made {
        Ok(_) if !check.found.is_empty() => {
            Err(protected::refusal_text("The package", &check.found))
        }
        other => other,
    };
    if made.is_err() {
        // The folder was empty or absent: leave it so, with nothing of the refused package in it.
        let _ = std::fs::remove_dir_all(dir);
        if existed {
            let _ = std::fs::create_dir_all(dir);
        }
    }
    // The model's own output: the ledger in `<model>/.logos/` names it (hash of its manifest) so a later search of the model's folder
    // skips it. A package received from another study is not in it and is read as data.
    // A package written somewhere that is not an output folder of the model needs no line. If the line cannot be written the package
    // is kept (it was valid and scanned) and the error is returned: until `logos publish adopt` records it, it is read as data,
    // which is the safe side (a valid package is never deleted for the ledger's sake).
    if let (Ok(_), Some(model_dir)) = (&made, plan.model_dir.as_deref())
        && protected::own_output_key(model_dir, dir).is_some()
        && let Err(e) = protected::record_own_package(model_dir, dir)
    {
        return Err(format!(
            "the package was written to {} but could not be recorded in the model's ledger ({e}); it is read as data until it is recorded (logos publish adopt)",
            dir.display()
        ));
    }
    made
}

/// The model's Info as the plan carries it ([`INFO_FILE`]), or nothing.
fn plan_info(plan: &Plan) -> String {
    plan.files
        .iter()
        .find(|f| f.part == Part::Doc && f.path == INFO_FILE)
        .and_then(|f| match &f.source {
            Source::Text(t) => Some(t.clone()),
            Source::File(p) => std::fs::read_to_string(p).ok(),
        })
        .unwrap_or_default()
}

/// The file the datasets' provenance list is in, at a package's root.
pub const DATASETS_FILE: &str = "datasets.toml";

/// The provenance list as TOML: `contains_protected_inputs` and a `[[datasets]]` table for each.
pub fn datasets_toml(inputs: &protected::ProtectedInputs) -> String {
    let mut doc = toml_edit::DocumentMut::new();
    doc.insert(
        "contains_protected_inputs",
        toml_edit::value(inputs.contains_protected_inputs()),
    );
    let mut list = toml_edit::ArrayOfTables::new();
    for e in inputs.datasets() {
        let mut t = toml_edit::Table::new();
        t.insert("file", toml_edit::value(e.file.as_str()));
        t.insert(
            "dictionary_sha256",
            toml_edit::value(e.dictionary_sha256.as_str()),
        );
        t.insert("class", toml_edit::value(e.class.as_str()));
        t.insert("indigenous", toml_edit::value(e.indigenous));
        let mut transforms = toml_edit::Array::new();
        for x in &e.transforms {
            transforms.push(x.as_str());
        }
        t.insert("transforms", toml_edit::value(transforms));
        t.insert("permission", toml_edit::value(e.permission.as_str()));
        t.insert("withdrawn", toml_edit::value(e.withdrawn));
        list.push(t);
    }
    doc.insert("datasets", toml_edit::Item::ArrayOfTables(list));
    format!(
        "# The datasets the model reads, from their dictionaries (`*.dictionary.toml`): class, permission and the\n\
         # transforms recorded. A package with a protected dataset carries only derived values that passed the scan.\n{doc}"
    )
}

/// Writing with the egress scan: a file with a hit is not written, and its findings are kept.
struct Check<'a> {
    inputs: Option<&'a protected::ProtectedInputs>,
    found: Vec<protected::Rule>,
}

impl Check<'_> {
    fn put(&mut self, dir: &Path, path: &str, bytes: &[u8]) -> Result<Written, String> {
        if let Some(i) = self.inputs {
            let hits = i.scan(path, bytes);
            if !hits.is_empty() {
                self.found.extend(hits);
                return Ok(Written {
                    path: path.to_owned(),
                    sha256: crate::sha256(bytes),
                    bytes: bytes.len() as u64,
                });
            }
        }
        put(dir, path, bytes)
    }
}

fn write_checked(
    layout: Layout,
    plan: &Plan,
    d: &Description,
    dir: &Path,
    check: &mut Check<'_>,
) -> Result<Package, String> {
    let mut written: Vec<Written> = Vec::new();
    let mut placed: BTreeMap<String, (Part, String)> = BTreeMap::new();
    for f in &plan.files {
        let path = place(layout, f.part, &f.path);
        if let Some((_, other)) = placed.get(&path) {
            return Err(format!(
                "{} and {other} would both be {path} in the package; rename one",
                f.path
            ));
        }
        let bytes = match &f.source {
            Source::File(p) => std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?,
            Source::Text(t) => t.clone().into_bytes(),
        };
        written.push(check.put(dir, &path, &bytes)?);
        placed.insert(path, (f.part, f.path.clone()));
    }
    let inputs: Vec<(String, String)> = plan
        .files
        .iter()
        .filter(|f| f.part == Part::Input)
        .map(|f| (place(layout, Part::Input, &f.path), f.path.clone()))
        .collect();
    written.push(check.put(
        dir,
        &place(layout, Part::Doc, README_FILE),
        readme(layout, d, plan, &inputs).as_bytes(),
    )?);
    for (name, text) in meta::root_files(d) {
        written.push(check.put(dir, name, text.as_bytes())?);
    }
    // Only when a dataset is protected, as `recording.json` has it: a package of public data is the bytes it always was.
    if let Some(i) = check.inputs
        && i.contains_protected_inputs()
    {
        let text = datasets_toml(i);
        written.push(check.put(dir, DATASETS_FILE, text.as_bytes())?);
    }

    // The crate: of the results folder in form A, of the whole package in form B.
    // The crate's root in the package, and the results folders' path in the crate.
    let (crate_root, results_prefix) = match layout {
        Layout::Comses => ("results/", ""),
        Layout::RoCrate => ("", "results/"),
    };
    let project_to_package: BTreeMap<String, String> = plan
        .files
        .iter()
        .filter(|f| matches!(f.part, Part::Code | Part::Input))
        .map(|f| (f.path.clone(), place(layout, f.part, &f.path)))
        .collect();
    let has_results = !plan.experiments.is_empty();
    if layout == Layout::RoCrate || has_results {
        let files: Vec<rocrate::CrateFile> = written
            .iter()
            .filter_map(|w| {
                let rel = w.path.strip_prefix(crate_root)?;
                Some(rocrate::CrateFile {
                    path: rel.to_owned(),
                    sha256: w.sha256.clone(),
                    bytes: w.bytes,
                    result: w.path.starts_with("results/"),
                    description: file_description(&w.path, placed.get(&w.path), d),
                })
            })
            .collect();
        let experiments = rocrate::experiments(&dir.join("results"), results_prefix)?;
        let resolve = |project_path: &str| match project_to_package.get(project_path) {
            Some(p) => match p.strip_prefix(crate_root) {
                Some(inside) => rocrate::Place::Inside(inside.to_owned()),
                None => rocrate::Place::Outside(p.clone()),
            },
            None => rocrate::Place::Missing,
        };
        let (name, description) = match layout {
            Layout::Comses => (
                format!("Results and evidence: {} {}", d.title, d.version),
                "The runs of the model's experiments, each described as a CreateAction with the \
                 tool that ran it, the files it read and what it wrote (Process Run Crate). The \
                 model is in this package's code folder and its inputs in data."
                    .to_owned(),
            ),
            Layout::RoCrate => (
                format!("{} {}", d.title, d.version),
                d.description.clone().unwrap_or_else(|| {
                    format!("The model {} with its results and their evidence.", d.title)
                }),
            ),
        };
        // Each recorded run inside the crate, as a dataset of its files.
        let run_sets: Vec<rocrate::RunSet> = plan
            .runs
            .iter()
            .filter_map(|r| {
                let at = place(layout, Part::Run, &r.folder);
                let id = format!("{}/", at.strip_prefix(crate_root)?);
                Some(rocrate::RunSet {
                    parts: files
                        .iter()
                        .filter(|f| f.path.starts_with(&id))
                        .map(|f| f.path.clone())
                        .collect(),
                    id,
                    name: r.name.clone(),
                    created: r.created.clone(),
                    description: r.description.clone(),
                    model_sha256: r.model_sha256.clone(),
                    stamp: r.stamp,
                })
            })
            .collect();
        let crate_json = rocrate::metadata(
            d,
            &name,
            &description,
            &files,
            &experiments,
            &resolve,
            &run_sets,
        );
        written.push(check.put(
            dir,
            &format!("{crate_root}{}", rocrate::FILE),
            meta::pretty(&crate_json).as_bytes(),
        )?);
    }

    // The manifest last, of every other file.
    let manifest_path = manifest_path(layout);
    let mut lines: Vec<String> = written
        .iter()
        .map(|w| format!("{}  {}", w.sha256, w.path))
        .collect();
    lines.sort_by(|a, b| a[66..].cmp(&b[66..]));
    written.push(check.put(dir, &manifest_path, (lines.join("\n") + "\n").as_bytes())?);
    written.sort_by(|a, b| a.path.cmp(&b.path));
    let bytes = written.iter().map(|w| w.bytes).sum();
    Ok(Package {
        layout,
        dir: dir.to_owned(),
        files: written,
        bytes,
    })
}

/// What a file of a package is, in a sentence, for its RO-Crate entity. `placed` is its part
/// and its path in the plan, for the files the plan put there.
fn file_description(path: &str, placed: Option<&(Part, String)>, d: &Description) -> String {
    let name = Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let fixed = match path {
        meta::CODEMETA_FILE => Some("The model's software metadata (CodeMeta 3.0)."),
        meta::CITATION_FILE => Some("How to cite the model (Citation File Format 1.2.0)."),
        meta::ZENODO_FILE => Some("The model's description for a Zenodo deposit."),
        meta::LICENSE_FILE => Some("The model's license and the results' license."),
        _ => None,
    };
    if let Some(f) = fixed {
        return f.to_owned();
    }
    let Some((part, plan_path)) = placed else {
        return if name == README_FILE {
            "What the package holds, and how to run the model and check the files.".to_owned()
        } else {
            format!("{name}, part of the package.")
        };
    };
    match part {
        Part::Code if *plan_path == d.model => format!("The model, {}.", d.title),
        Part::Code if name == PROJECT_FILE => {
            "Logos's project file: the model, its files and its description.".to_owned()
        }
        Part::Code if name.ends_with(".experiments.toml") => "The model's experiments.".to_owned(),
        Part::Code if name.ends_with(".odd.json") => {
            "The model's ODD as Logos keeps it.".to_owned()
        }
        Part::Code if name.ends_with(".nls") => "NetLogo code the model includes.".to_owned(),
        Part::Code if name.ends_with(".py") => "Python code the model runs.".to_owned(),
        Part::Code if name == "requirements.txt" => {
            "The Python packages the model needs.".to_owned()
        }
        Part::Code if name == logos_llm::bridge::SETTINGS_FILE => {
            "The LLM bridge's settings.".to_owned()
        }
        Part::Code => format!("{plan_path}, a file of the model's project."),
        Part::Input if name.ends_with(".dictionary.toml") => {
            "A data dictionary: the columns of an input file.".to_owned()
        }
        Part::Input => format!("An input the model reads, as {plan_path}."),
        Part::Doc if name == ODD_FILE => "The model's ODD description.".to_owned(),
        Part::Doc if name == INFO_FILE => "The model's Info tab.".to_owned(),
        Part::Doc => "Documentation of the model.".to_owned(),
        Part::Run if name == "recording.json" => {
            "What a recorded run of the model is: its settings, seed, steps, counts and files.".to_owned()
        }
        Part::Run if name == "run.toml" => {
            "A kept run's name, when it was kept, its settings, seed and steps, and the model's stamp.".to_owned()
        }
        Part::Run => format!("{plan_path}, a file of a recorded run of the model."),
        Part::Result => {
            let (experiment, rest) = plan_path.split_once('/').unwrap_or(("", plan_path));
            let run = |prefix: &str, suffix: &str| {
                rest.strip_prefix(prefix)
                    .and_then(|r| r.strip_suffix(suffix))
                    .and_then(|n| n.parse::<u64>().ok())
            };
            if rest == EXPERIMENT_FILE {
                format!(
                    "What {experiment} ran: its runs, variables, metrics and the files' hashes."
                )
            } else if let Some(n) = run("runs/", ".json") {
                format!("Run {n}'s record: its settings, seed, measurements and what it read.")
            } else if let Some(n) = run("calls/run-", ".jsonl") {
                format!("Run {n}'s recorded language model calls.")
            } else if rest == "calls/outside-runs.jsonl" {
                "Language model calls made outside any run.".to_owned()
            } else if rest == replies::MANIFEST_FILE {
                "The recorded replies' manifest, in Logos's reply format.".to_owned()
            } else if rest == README_FILE {
                "What the recorded replies are and how to replay them.".to_owned()
            } else if rest == logos_experiment::results::TABLE_FILE {
                format!("{experiment}'s table output.")
            } else if rest == logos_experiment::results::PARQUET_FILE {
                format!("Every measurement of {experiment}.")
            } else {
                format!("{rest}, in the results of {experiment}.")
            }
        }
    }
}

/// `docs/README.md`: what is where, how to run and check it, the licenses and the authors,
/// for a reader who doesn't know Logos.
fn readme(layout: Layout, d: &Description, plan: &Plan, inputs: &[(String, String)]) -> String {
    let code = match layout {
        Layout::Comses => "code",
        Layout::RoCrate => "model",
    };
    let mut out = format!("# {} {}\n\n", d.title, d.version);
    if let Some(t) = &d.description {
        out.push_str(&format!("{t}\n\n"));
    }
    out.push_str(&format!(
        "A {} {} model, packaged with its results and their evidence on {}.\n\n## What is where\n\n",
        d.tool, d.tool_version, d.date
    ));
    match layout {
        Layout::Comses => out.push_str(
            "- `code/`: the model, the files it includes, and Logos's project file \
             (`logos.toml`) with the model's experiments and ODD data.\n\
             - `data/`: the input files the model reads.\n",
        ),
        Layout::RoCrate => out.push_str(
            "- `ro-crate-metadata.json`: an RO-Crate (1.3, Process Run Crate 0.6) describing \
             every file and each run.\n\
             - `model/`: the model and its files at the paths it reads them from, with \
             Logos's project file (`logos.toml`).\n",
        ),
    }
    out.push_str("- `docs/`: this file");
    if plan
        .files
        .iter()
        .any(|f| f.part == Part::Doc && f.path == ODD_FILE)
    {
        out.push_str(&format!(", the ODD description (`{ODD_FILE}`)"));
    }
    if plan
        .files
        .iter()
        .any(|f| f.part == Part::Doc && f.path == INFO_FILE)
    {
        out.push_str(&format!(" and the model's Info tab (`{INFO_FILE}`)"));
    }
    out.push_str(".\n");
    if plan.experiments.is_empty() {
        out.push_str("- `results/`: no results were included.\n");
    } else {
        out.push_str(&format!(
            "- `results/`: one folder per experiment's results ({}): `experiment.json` says \
             what was run, `runs/` holds each run's settings, seed, measurements and the \
             SHA-256 of every file it read, and `table.csv` is NetLogo's table output. A \
             folder with `calls/` holds the run's recorded language model replies \
             (`manifest.json` and `README.md` there describe them; they hold no keys).\n",
            plan.experiments
                .iter()
                .map(|e| format!("`{e}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        if layout == Layout::Comses {
            out.push_str(
                "  `results/ro-crate-metadata.json` describes each run (RO-Crate 1.3, Process \
                 Run Crate 0.6).\n",
            );
        }
    }
    out.push_str(
        "- At the top: `codemeta.json`, `CITATION.cff`, `.zenodo.json` and `LICENSE`, all \
         written from one description of the model.\n\n## Running the model\n\n",
    );
    out.push_str(&format!(
        "Open `{code}/{}` in {} {}.",
        d.model, d.tool, d.tool_version
    ));
    if !d.extensions.is_empty() {
        out.push_str(&format!(
            " It uses the extensions {}.",
            d.extensions
                .iter()
                .map(|e| format!("`{e}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out.push('\n');
    if layout == Layout::Comses && !inputs.is_empty() {
        out.push_str(
            "\nThe model reads its inputs at these paths, relative to its own folder; copy \
             each into `code/` first:\n\n",
        );
        for (package, project) in inputs {
            out.push_str(&format!("- `{package}` to `code/{project}`\n"));
        }
    }
    out.push_str(&format!(
        "\nLogos opens `{code}/` as a project. It reruns an experiment with `logos run`, and \
         replays recorded replies with no keys or network with `logos replies import \
         results/EXPERIMENT FOLDER --replay`.\n\n## Checking the files\n\n"
    ));
    let manifest = manifest_path(layout);
    out.push_str(&format!(
        "`{manifest}` lists every file's SHA-256. From the package's folder, \
         `sha256sum -c {manifest}` checks them all.\n\n## Licenses\n\n{}\n",
        meta::licenses_sentence(d)
    ));
    if let Some(c) = d.derived_from.as_ref().and_then(|s| s.citation.as_ref()) {
        out.push_str(&format!("\nThe source model's attribution: {c}\n"));
    }
    if !d.authors.is_empty() {
        out.push_str("\n## Authors\n\n");
        for a in &d.authors {
            match &a.orcid {
                Some(o) => out.push_str(&format!("- {} (ORCID {o})\n", a.name)),
                None => out.push_str(&format!("- {}\n", a.name)),
            }
        }
    }
    if !d.related.is_empty() {
        out.push_str("\n## Related publications\n\n");
        for r in &d.related {
            out.push_str(&format!("- {}", r.citation));
            if let Some(doi) = &r.doi {
                out.push_str(&format!(" {}", crate::describe::doi_url(doi)));
            } else if let Some(u) = &r.url {
                out.push_str(&format!(" {u}"));
            }
            out.push('\n');
        }
    }
    out
}

/// Where a package's manifest is: in `results/` in CoMSES's layout (CoMSES takes no files
/// at the top), at the top of the RO-Crate.
pub fn manifest_path(layout: Layout) -> String {
    match layout {
        Layout::Comses => format!("results/{MANIFEST_FILE}"),
        Layout::RoCrate => MANIFEST_FILE.to_owned(),
    }
}

/// The plan of form A from a package in form B (the RO-Crate), for uploading to CoMSES: the
/// project in `model/` is split into `code/` and `data/` by what its `logos.toml` says, and
/// `docs/` and `results/` are kept. Its description is read from `model/logos.toml`, with the
/// release date of the package's `codemeta.json`.
///
/// Protected data: the new package is scanned and checked like any other, against `source` (the folder the
/// RO-Crate was made from) when given, else against the RO-Crate's own `model/`. An RO-Crate that lists any dataset (a
/// `datasets.toml`, a data dictionary, an input in its `logos.toml`) is refused without `source`: its raw values are
/// not in it, and a `datasets.toml` deleted from it must not make it count as public.
pub fn comses_from_crate(
    package: &Path,
    source: Option<&Path>,
) -> Result<(Description, Plan), String> {
    let model = package.join("model");
    if source.is_none() && crate_needs_source(package) {
        return Err(format!(
            "{} has data inputs that are not all public, or not all described: give the project folder it was made \
             from, so that the protected-data scan and the withdrawal check run again against the raw files",
            package.display()
        ));
    }
    let project = Project::open(&model).map_err(|e| {
        format!(
            "{} isn't a package in the RO-Crate form (no model/logos.toml): {e}",
            package.display()
        )
    })?;
    let date = std::fs::read_to_string(package.join(meta::CODEMETA_FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["datePublished"].as_str().map(str::to_owned));
    let (d, _) = Description::read(&project, date.as_deref())?;
    let inputs: Vec<String> = project
        .files()
        .map_err(|e| e.to_string())?
        .into_iter()
        .flat_map(|f| {
            let mut v = Vec::new();
            if f.role == Role::Input {
                v.push(f.path);
            }
            v.extend(f.dictionary);
            v
        })
        .collect();
    let mut plan = Plan {
        model_dir: Some(source.map_or_else(|| model.clone(), Path::to_path_buf)),
        excluded: source.map(|_| package.to_path_buf()).into_iter().collect(),
        ..Plan::default()
    };
    for f in walk(&model) {
        let part = if inputs.contains(&f) || f.starts_with("data/") {
            Part::Input
        } else if f.starts_with("reference/") || f.starts_with("runs/") {
            Part::Run
        } else {
            Part::Code
        };
        plan.add(part, &f, Source::File(model.join(&f)));
    }
    for f in walk(&package.join("docs")) {
        if f != README_FILE {
            plan.add(Part::Doc, &f, Source::File(package.join("docs").join(&f)));
        }
    }
    let results = package.join("results");
    for f in walk(&results) {
        plan.add(Part::Result, &f, Source::File(results.join(&f)));
    }
    if let Ok(entries) = std::fs::read_dir(&results) {
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|e| e.path().join(EXPERIMENT_FILE).is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        plan.experiments = names;
    }
    Ok((d, plan))
}

/// Whether converting an RO-Crate needs the project it was made from: unless every dictionary in its `model/` is
/// readable, public in every class present, not withdrawn and not derived (no transforms, no `derived_from`: a derived file may
/// come from protected data), and every input its `model/logos.toml` lists has such a dictionary. A `datasets.toml` (written only
/// beside protected inputs) or a project that cannot be read needs it too.
fn crate_needs_source(package: &Path) -> bool {
    if package.join(DATASETS_FILE).exists() {
        return true;
    }
    let model = package.join("model");
    let plain_public = |rel: &str| -> bool {
        let Ok(text) = std::fs::read_to_string(model.join(rel)) else {
            return false;
        };
        let derived = text
            .parse::<toml_edit::DocumentMut>()
            .map_or(true, |d| d.contains_key("derived_from"));
        protected::parse_dictionary(&text).is_ok_and(|s| {
            !s.withdrawn
                && !s.indigenous
                && !s.class_not_set
                && s.transforms.is_empty()
                && s.classes().all(|c| c == protected::vocabulary::PUBLIC)
        }) && !derived
    };
    if walk(&model)
        .iter()
        .any(|f| f.ends_with(protected::vocabulary::DICTIONARY_SUFFIX) && !plain_public(f))
    {
        return true;
    }
    match Project::open(&model).map(|p| p.files()) {
        Ok(Ok(files)) => files
            .iter()
            .filter(|f| f.role == Role::Input)
            .any(|f| f.dictionary.as_deref().is_none_or(|d| !plain_public(d))),
        _ => true,
    }
}

/// Checks a written package against its manifest: every file listed is there with its
/// SHA-256, and no file is unlisted. Returns the differences.
pub fn verify(dir: &Path, layout: Layout) -> Result<Vec<String>, String> {
    let manifest = manifest_path(layout);
    let text =
        std::fs::read_to_string(dir.join(&manifest)).map_err(|e| format!("{manifest}: {e}"))?;
    let mut listed = BTreeMap::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let (hash, path) = line
            .split_once("  ")
            .ok_or_else(|| format!("{manifest}: a line isn't `HASH  PATH`: {line}"))?;
        listed.insert(path.to_owned(), hash.to_owned());
    }
    let mut out = Vec::new();
    for f in walk(dir) {
        if f == manifest {
            continue;
        }
        match listed.remove(&f) {
            None => out.push(format!("{f} isn't in the manifest")),
            Some(h) => {
                if hash_file(&dir.join(&f)).ok().as_deref() != Some(h.as_str()) {
                    out.push(format!("{f} differs from the manifest"));
                }
            }
        }
    }
    out.extend(listed.into_keys().map(|f| format!("{f} is missing")));
    Ok(out)
}

/// A package written earlier, read from `dir`: an RO-Crate when `ro-crate-metadata.json` is
/// at its top, else CoMSES's layout. Its files must match its manifest.
pub fn open(dir: &Path) -> Result<Package, String> {
    let layout = if dir.join(rocrate::FILE).is_file() {
        Layout::RoCrate
    } else if dir.join(manifest_path(Layout::Comses)).is_file() {
        Layout::Comses
    } else {
        return Err(format!(
            "{} isn't a package Logos wrote (it has no {} or {})",
            dir.display(),
            rocrate::FILE,
            manifest_path(Layout::Comses)
        ));
    };
    let differences = verify(dir, layout)?;
    if !differences.is_empty() {
        return Err(format!(
            "{} changed since it was packaged: {}; package it again",
            dir.display(),
            differences.join("; ")
        ));
    }
    let mut files = Vec::new();
    for f in walk(dir) {
        let bytes = std::fs::read(dir.join(&f)).map_err(|e| format!("{f}: {e}"))?;
        files.push(Written {
            sha256: crate::sha256(&bytes),
            bytes: bytes.len() as u64,
            path: f,
        });
    }
    let bytes = files.iter().map(|w| w.bytes).sum();
    Ok(Package {
        layout,
        dir: dir.to_owned(),
        files,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dictionary that says `indigenous = true` is not plain public, whatever its class: converting the crate
    /// needs the project it was made from (and so the land-acknowledgement check), like a protected one. A plain public one does not.
    #[test]
    fn an_indigenous_public_dictionary_is_not_plain_public() {
        for (extra, needs) in [("", false), ("indigenous = true\n", true)] {
            let d = tempfile::tempdir().unwrap();
            let model = d.path().join("model");
            std::fs::create_dir_all(model.join("data")).unwrap();
            std::fs::write(
                model.join("logos.toml"),
                "[project]\nmodel = \"Camps.nlogox\"\n\n[[files]]\npath = \"data/a.csv\"\nrole = \"input\"\ndictionary = \"data/a.dictionary.toml\"\n\n[[authors]]\nname = \"Ada Lovelace\"\n\n[publication]\ntitle = \"Invented\"\ndescription = \"Invented.\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\n",
            )
            .unwrap();
            std::fs::write(model.join("Camps.nlogox"), "<model/>").unwrap();
            std::fs::write(model.join("data/a.csv"), "a,b\n1,2\n").unwrap();
            std::fs::write(
                model.join("data/a.dictionary.toml"),
                format!("[sensitivity]\nclass = \"public\"\n{extra}"),
            )
            .unwrap();
            assert_eq!(crate_needs_source(d.path()), needs, "{extra:?}");
        }
    }
}
