//! A recorded experiment's replies as one file: what a
//! replay needs and nothing secret, so others can run the experiment again exactly, with no
//! keys, no network and no compute. The format is `docs/replies-format.md`.
//!
//! The file is a zip holding `manifest.json` (the format, the experiment, the engine, the
//! model's and input files' SHA-256, each run's seed and calls, the license and authors, and
//! the SHA-256 of every other file in it), the results folder's `experiment.json` and run
//! records (`runs/`), and the recorded calls (`calls/`), which already hold no keys;
//! export scrubs them again with the provider keys in its environment. With `with_model`, the
//! model and its input files are in it too (`project/`), so it replays on its own.
//! `ro-crate-metadata.json` describes it all as an RO-Crate 1.1, for repositories and journals;
//! Logos itself never reads it.
//!
//! Import checks the zip's own hashes, then the model and input files of the folder it is
//! imported into against the recorded hashes, and says what differs; when they match it
//! writes a results folder there that `logos run --replay` runs.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::provenance::{HashedFile, hash_file};
use crate::results::{EXPERIMENT_FILE, RUNS_DIR, ResultsDir, RunMeta};

/// The `format` of a manifest.
pub const FORMAT: &str = "logos-replies";
/// The format's version; an import refuses a newer one.
pub const VERSION: u32 = 1;
pub const MANIFEST_FILE: &str = "manifest.json";
/// The folder in the zip with the model and its input files, when they are included.
pub const PROJECT_DIR: &str = "project";
/// The folder in the zip with each run's calls.
pub const CALLS_DIR: &str = "calls";
/// The RO-Crate description of the zip.
pub const RO_CRATE_FILE: &str = "ro-crate-metadata.json";
/// The license export suggests: none is the default.
pub const SUGGESTED_LICENSE: &str = "CC-BY-4.0";
/// The usual ending of an exported file's name.
pub const EXTENSION: &str = "replies.zip";

/// What the manifest says about one run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunEntry {
    pub run: u64,
    /// The seed the run started from; `None` when the experiment set its own. An
    /// integer of any size, as tools differ: a JSON number when it fits in a signed 64-bit
    /// integer (NetLogo's are 32-bit), else a string of decimal digits.
    pub seed: Option<Value>,
    pub calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Providers and models the run's calls went to.
    pub models: Vec<String>,
}

/// Someone who made the model and its results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub name: String,
    /// An ORCID iD, `0000-0002-1825-0097`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orcid: Option<String>,
}

/// One file in the zip besides the manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}

/// The build id a recording is made by: Logos's version and the commit it was built from, the
/// same text `logos --version` prints after `logos ` (`build.rs` shares the commit mechanism).
pub fn build_id() -> String {
    format!("{} ({})", env!("LOGOS_VERSION"), env!("LOGOS_COMMIT"))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    /// The build of Logos that exported it: the version and the short commit, as `logos
    /// --version` prints them (`0.1.0 (1a2b3c4d5e6f)`, 12 characters of the commit;
    /// `-dirty` follows it when the build had uncommitted changes). A manifest without the
    /// commit has the bare version (`0.0.0`), which stays valid.
    pub logos_version: String,
    pub experiment: String,
    /// The tool whose language the model is written in (`NetLogo`) and the version its results are
    /// those of.
    pub tool: String,
    pub tool_version: String,
    /// The engine that ran it (`netlogo`, `native`) and its version as the results record it:
    /// a recording replays on the engine that made it.
    pub engine: String,
    pub engine_version: String,
    /// When the experiment was recorded (the results folder's creation, RFC 3339).
    pub recorded: String,
    /// The experiment's run count; `runs` lists those with recorded calls.
    pub run_count: u64,
    /// The model's path in the project.
    pub model: String,
    /// The files the runs depended on, with their SHA-256, as the results recorded them.
    pub files: Vec<HashedFile>,
    pub runs: Vec<RunEntry>,
    /// Calls made outside any run (pre- and post-experiment commands).
    #[serde(default)]
    pub outside_runs: u64,
    /// Whether the model and input files are in `project/`.
    #[serde(default)]
    pub with_model: bool,
    /// The license the replies are offered under (an SPDX id such as `CC-BY-4.0`, or a URL);
    /// `None` when none was chosen. The model's own license is the model's.
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub authors: Vec<Person>,
    /// The datasets the model's project reads, from their dictionaries; left out when there are
    /// none, so a package of a model without dictionaries carries no dataset entries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub datasets: Vec<crate::protected::DatasetEntry>,
    /// Whether any of them is protected (a class other than public and unreviewed); left out when not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub contains_protected_inputs: bool,
    pub contents: Vec<Content>,
}

#[derive(Debug, Clone, Default)]
pub struct ExportOptions {
    /// Put the model and its input files in the zip.
    pub with_model: bool,
    /// Write the files into a folder instead of a zip, for a package whose own RO-Crate
    /// describes them: the same files, without `ro-crate-metadata.json`.
    pub folder: bool,
    /// The license, or `None` to leave the replies unlicensed.
    pub license: Option<String>,
    pub authors: Vec<Person>,
    /// Values to remove from the calls wherever they appear, besides the provider keys in this
    /// process's environment.
    pub secrets: Vec<(String, String)>,
}

/// An export's result.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExportedReplies {
    pub file: PathBuf,
    pub runs: u64,
    pub calls: u64,
    pub bytes: u64,
    pub sha256: String,
    /// The license the replies are offered under; `None` when unlicensed.
    pub license: Option<String>,
    pub authors: Vec<Person>,
    /// Whether the model and its files are in it, with their own license.
    pub with_model: bool,
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A path in the project that can go into a zip and come out of one: relative, with no `..`.
fn portable(path: &str) -> bool {
    let p = Path::new(path);
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains(':')
        && p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Writes `results`' recorded experiment to `out` (a zip).
pub fn export(
    results: &Path,
    out: &Path,
    options: &ExportOptions,
) -> Result<ExportedReplies, String> {
    let r = ResultsDir::open(results).map_err(|e| e.to_string())?;
    let meta = &r.meta;
    let provenance = meta.provenance.as_ref().ok_or_else(|| {
        format!(
            "{} has no record of its model's and input files' hashes; record the experiment \
             again to export it",
            results.display()
        )
    })?;
    let store = logos_llm::Store::new(results);
    let recorded = store.runs();
    if recorded.is_empty() {
        return Err(format!(
            "{} has no recorded language model calls; record them with logos run --record-llm",
            results.display()
        ));
    }
    let model = provenance
        .files
        .iter()
        .find(|f| f.role == "model")
        .map(|f| f.path.clone())
        .ok_or("the results don't name their model file")?;
    let identity = provenance.engine_identity();
    // Protected data: a dataset no tool may ship refuses the export before anything is read.
    let inputs = crate::protected::ProtectedInputs::of_model_folder(&meta.project);
    if !inputs.refusals().is_empty() {
        return Err(crate::protected::refusal_text(
            "The replies' export",
            inputs.refusals(),
        ));
    }
    let mut secrets = options.secrets.clone();
    for k in crate::llm::PROVIDER_KEYS {
        if let Ok(v) = std::env::var(k) {
            secrets.push(((*k).to_owned(), v));
        }
    }
    let secrets = logos_llm::Secrets::new(secrets);

    // The files, in a fixed order, so the same results export to the same bytes.
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    files.push((
        EXPERIMENT_FILE.to_owned(),
        read(&results.join(EXPERIMENT_FILE))?,
    ));
    let saved = r.saved().map_err(|e| e.to_string())?;
    let mut runs = Vec::new();
    let mut total_calls = 0;
    for s in &saved {
        let n = s.result.run_number;
        let name = format!("{RUNS_DIR}/{n:06}.json");
        files.push((name.clone(), read(&results.join(&name))?));
        let calls = store.load(n).map_err(|e| e.to_string())?;
        if calls.is_empty() && !recorded.contains(&n) {
            continue;
        }
        let mut models: Vec<String> = calls
            .iter()
            .map(|c| {
                format!(
                    "{}/{}",
                    c.provider.as_str(),
                    c.model.as_deref().unwrap_or("?")
                )
            })
            .collect();
        models.sort();
        models.dedup();
        runs.push(RunEntry {
            run: n,
            seed: s.record.as_ref().and_then(|r| r.seed).map(Value::from),
            calls: calls.len() as u64,
            input_tokens: calls.iter().map(|c| c.tokens.input.unwrap_or(0)).sum(),
            output_tokens: calls.iter().map(|c| c.tokens.output.unwrap_or(0)).sum(),
            models,
        });
        total_calls += calls.len() as u64;
    }
    for n in &recorded {
        let file = if *n == 0 {
            "outside-runs.jsonl".to_owned()
        } else if runs.iter().any(|r| r.run == *n) {
            format!("run-{n:06}.jsonl")
        } else {
            // Calls of a run that didn't finish: nothing to replay against.
            continue;
        };
        let text =
            std::fs::read_to_string(store.dir().join(&file)).map_err(|e| format!("{file}: {e}"))?;
        let scrubbed: String = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| secrets.scrub(l) + "\n")
            .collect();
        files.push((format!("{CALLS_DIR}/{file}"), scrubbed.into_bytes()));
    }
    let outside_runs = if recorded.contains(&0) {
        store.load(0).map_err(|e| e.to_string())?.len() as u64
    } else {
        0
    };
    if options.with_model {
        for f in &provenance.files {
            if f.sha256.is_none() {
                continue;
            }
            if !portable(&f.path) {
                return Err(format!(
                    "{} is outside the project folder, so it can't go in the file; move it \
                     into the project or export without the model",
                    f.path
                ));
            }
            let bytes = read(&meta.project.join(&f.path))?;
            // The writer guard (hashed files cannot be rewritten, so a file with answer keys stops the export).
            logos_nlogox::outbound::ensure_clean(&f.path, &bytes)?;
            files.push((format!("{PROJECT_DIR}/{}", f.path), bytes));
        }
    }
    let manifest = Manifest {
        format: FORMAT.into(),
        version: VERSION,
        logos_version: build_id(),
        experiment: meta.experiment.clone(),
        tool: identity.tool,
        tool_version: identity.tool_version,
        engine: identity.engine,
        engine_version: meta.netlogo_version.clone(),
        recorded: meta.created.clone(),
        run_count: meta.run_count,
        model,
        files: provenance.files.clone(),
        runs,
        outside_runs,
        with_model: options.with_model,
        license: options
            .license
            .as_ref()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty()),
        authors: options.authors.clone(),
        datasets: inputs.datasets().to_vec(),
        contains_protected_inputs: inputs.contains_protected_inputs(),
        contents: files
            .iter()
            .map(|(path, bytes)| Content {
                path: path.clone(),
                sha256: sha256(bytes),
                bytes: bytes.len() as u64,
            })
            .collect(),
    };

    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).expect("JSON serializes");
    let readme_bytes = readme(&manifest).into_bytes();
    // The egress scan: no file of the export may hold a raw value of a protected dataset (a call's prompt can quote one).
    let mut found = Vec::new();
    for (name, bytes) in files.iter().chain(
        [
            (MANIFEST_FILE.to_owned(), manifest_bytes.clone()),
            (README_FILE.to_owned(), readme_bytes.clone()),
        ]
        .iter(),
    ) {
        found.extend(inputs.scan(name, bytes));
    }
    if !found.is_empty() {
        return Err(crate::protected::refusal_text(
            "The replies' export",
            &found,
        ));
    }
    if options.folder {
        if std::fs::read_dir(out).is_ok_and(|mut d| d.next().is_some()) {
            return Err(format!("{} isn't empty", out.display()));
        }
        let put = |name: &str, bytes: &[u8]| -> Result<(), String> {
            let path = out.join(name);
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
        };
        put(MANIFEST_FILE, &manifest_bytes)?;
        put(README_FILE, &readme_bytes)?;
        for (name, bytes) in &files {
            put(name, bytes)?;
        }
        return Ok(ExportedReplies {
            file: out.to_owned(),
            runs: manifest.runs.len() as u64,
            calls: total_calls,
            bytes: (manifest_bytes.len() + readme_bytes.len()) as u64
                + manifest.contents.iter().map(|c| c.bytes).sum::<u64>(),
            sha256: sha256(&manifest_bytes),
            license: manifest.license.clone(),
            authors: manifest.authors.clone(),
            with_model: manifest.with_model,
        });
    }
    let tmp = out.with_extension("zip.tmp");
    {
        let f = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        let mut w = zip::ZipWriter::new(f);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
            w.start_file(name, options).map_err(|e| e.to_string())?;
            w.write_all(bytes).map_err(|e| e.to_string())
        };
        let crate_bytes =
            serde_json::to_vec_pretty(&ro_crate(&manifest, &manifest_bytes, &readme_bytes))
                .expect("JSON serializes");
        put(MANIFEST_FILE, &manifest_bytes)?;
        put(README_FILE, &readme_bytes)?;
        put(RO_CRATE_FILE, &crate_bytes)?;
        for (name, bytes) in &files {
            put(name, bytes)?;
        }
        w.finish().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, out).map_err(|e| format!("{}: {e}", out.display()))?;
    let bytes = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    Ok(ExportedReplies {
        file: out.to_owned(),
        runs: manifest.runs.len() as u64,
        calls: total_calls,
        bytes,
        sha256: hash_file(out).map_err(|e| e.to_string())?,
        license: manifest.license.clone(),
        authors: manifest.authors.clone(),
        with_model: manifest.with_model,
    })
}

const README_FILE: &str = "README.md";

/// What a reader of the zip sees first.
fn readme(m: &Manifest) -> String {
    let mut text = format!(
        "# Recorded language model replies: {experiment}\n\n\
         The replies of {runs} run(s) of the experiment `{experiment}` of `{model}`, recorded \
         with Logos on {tool} {tool_version}'s {engine} engine ({recorded}). With them, anyone can run the experiment again \
         exactly, with no keys, no network and no compute: every language model call is \
         answered from the recording, and each run starts from its recorded seed.\n\n\
         To replay, in the folder of the model (the same model and input files; Logos checks \
         their SHA-256 in `manifest.json` and says what differs):\n\n\
         ```\nlogos replies import THIS-FILE --replay\n```\n\n\
         `manifest.json` describes the contents; `calls/` holds each run's calls as JSON \
         lines, `runs/` the recorded run records and their measurements, and \
         `ro-crate-metadata.json` the whole as an RO-Crate. The format is documented in \
         Logos's repository, `docs/replies-format.md`.\n",
        experiment = m.experiment,
        runs = m.runs.len(),
        model = m.model,
        tool = m.tool,
        tool_version = m.tool_version,
        engine = m.engine,
        recorded = m.recorded,
    );
    if !m.authors.is_empty() {
        let names: Vec<String> = m
            .authors
            .iter()
            .map(|a| match &a.orcid {
                Some(o) => format!("{} (https://orcid.org/{o})", a.name),
                None => a.name.clone(),
            })
            .collect();
        text.push_str(&format!("\nAuthors: {}.\n", names.join("; ")));
    }
    text.push_str(&match &m.license {
        Some(l) => format!("\nThe replies and this description are offered under {l}."),
        None => "\nNo license was chosen for the replies.".to_owned(),
    });
    if m.with_model {
        text.push_str(&format!(
            " The model and its files in `{PROJECT_DIR}/` keep their own license, which travels \
             with them (the NetLogo Models Library's models are CC BY-NC-SA)."
        ));
    }
    text.push('\n');
    text
}

/// The SPDX page of a license id, or the license as given when it is already a URL.
fn license_id(l: &str) -> String {
    if l.contains("://") {
        l.to_owned()
    } else {
        format!("https://spdx.org/licenses/{l}")
    }
}

fn encoding(path: &str) -> &'static str {
    if path.ends_with(".jsonl") {
        "application/x-ndjson"
    } else if path.ends_with(".json") {
        "application/json"
    } else if path.ends_with(".md") {
        "text/markdown"
    } else if path.ends_with(".nlogox") {
        "application/xml"
    } else if path.ends_with(".toml") {
        "application/toml"
    } else {
        "application/octet-stream"
    }
}

/// The RO-Crate 1.1 description of the zip: the root dataset
/// with its name, description, date, license and authors, one File entity per file with its
/// size and SHA-256, and the model it was recorded with. Made only from the manifest, so it is
/// the same for the same results.
fn ro_crate(m: &Manifest, manifest: &[u8], readme_bytes: &[u8]) -> Value {
    use serde_json::json;
    let mut files: Vec<(String, String, u64)> = vec![
        (
            MANIFEST_FILE.into(),
            sha256(manifest),
            manifest.len() as u64,
        ),
        (
            README_FILE.into(),
            sha256(readme_bytes),
            readme_bytes.len() as u64,
        ),
    ];
    files.extend(
        m.contents
            .iter()
            .map(|c| (c.path.clone(), c.sha256.clone(), c.bytes)),
    );
    let model_file = format!("{PROJECT_DIR}/{}", m.model);
    let model_hash = m
        .files
        .iter()
        .find(|f| f.role == "model")
        .and_then(|f| f.sha256.clone());
    let model_id = if m.with_model {
        model_file.clone()
    } else {
        "#model".to_owned()
    };
    let person_id = |i: usize, a: &Person| match &a.orcid {
        Some(o) => format!("https://orcid.org/{o}"),
        None => format!("#author-{}", i + 1),
    };
    let description = format!(
        "The recorded language model replies of {} run(s) of the experiment {} of the {} \
         model {}, recorded with Logos ({} {}, engine {}): with them the experiment replays \
         exactly, with no keys, network or compute. The format is Logos's logos-replies, \
         version {}.",
        m.runs.len(),
        m.experiment,
        m.tool,
        m.model,
        m.tool,
        m.tool_version,
        m.engine_version,
        m.version
    );
    let mut root = json!({
        "@id": "./",
        "@type": "Dataset",
        "name": format!("Recorded language model replies: {}", m.experiment),
        "description": description,
        "datePublished": m.recorded.get(..10).unwrap_or(&m.recorded),
        "isBasedOn": {"@id": model_id},
        "hasPart": files.iter().map(|(p, ..)| json!({"@id": p})).collect::<Vec<_>>(),
    });
    if let Some(l) = &m.license {
        root["license"] = json!({"@id": license_id(l)});
    }
    if !m.authors.is_empty() {
        root["author"] = Value::Array(
            m.authors
                .iter()
                .enumerate()
                .map(|(i, a)| json!({"@id": person_id(i, a)}))
                .collect(),
        );
    }
    let mut graph = vec![
        json!({
            "@id": RO_CRATE_FILE,
            "@type": "CreativeWork",
            "conformsTo": {"@id": "https://w3id.org/ro/crate/1.1"},
            "about": {"@id": "./"},
        }),
        root,
    ];
    for (path, hash, bytes) in &files {
        let name = path.rsplit('/').next().unwrap_or(path);
        let mut f = json!({
            "@id": path,
            "@type": "File",
            "name": name,
            "encodingFormat": encoding(path),
            "contentSize": bytes.to_string(),
            "sha256": hash,
        });
        if *path == model_file {
            f["@type"] = json!(["File", "SoftwareSourceCode"]);
            f["programmingLanguage"] = json!(m.tool);
        }
        graph.push(f);
    }
    if !m.with_model {
        let mut model = json!({
            "@id": "#model",
            "@type": "SoftwareSourceCode",
            "name": m.model,
            "programmingLanguage": m.tool,
            "description": "The model the replies were recorded with, named by its SHA-256; it \
                            is published separately.",
        });
        if let Some(h) = model_hash {
            model["identifier"] = json!(format!("sha256:{h}"));
        }
        graph.push(model);
    }
    for (i, a) in m.authors.iter().enumerate() {
        graph.push(json!({"@id": person_id(i, a), "@type": "Person", "name": a.name}));
    }
    if let Some(l) = &m.license {
        graph.push(json!({"@id": license_id(l), "@type": "CreativeWork", "name": l}));
    }
    json!({
        "@context": [
            "https://w3id.org/ro/crate/1.1/context",
            {"sha256": "https://w3id.org/ro/terms/workflow-run#sha256"},
        ],
        "@graph": graph,
    })
}

/// An exported file, read and checked.
pub struct Package {
    pub manifest: Manifest,
    files: BTreeMap<String, Vec<u8>>,
}

/// Reads an exported file and checks every file in it against the manifest.
pub fn open(file: &Path) -> Result<Package, String> {
    if file.is_dir() {
        return open_folder(file);
    }
    let f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut files = BTreeMap::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        if entry.enclosed_name().is_none() || !portable(&name) {
            return Err(format!(
                "{} holds a file outside itself: {name}",
                file.display()
            ));
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        files.insert(name, bytes);
    }
    checked(file, files)
}

/// The folder form: the zip's files at the same paths, read as the manifest lists them.
fn open_folder(dir: &Path) -> Result<Package, String> {
    let read = |name: &str| {
        let p = dir.join(name);
        std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
    };
    let manifest_bytes = read(MANIFEST_FILE)?;
    let manifest: Manifest =
        serde_json::from_slice(&manifest_bytes).map_err(|e| format!("{MANIFEST_FILE}: {e}"))?;
    let mut files = BTreeMap::new();
    files.insert(MANIFEST_FILE.to_owned(), manifest_bytes);
    for c in &manifest.contents {
        if !portable(&c.path) {
            return Err(format!(
                "{MANIFEST_FILE} names a file outside the folder: {}",
                c.path
            ));
        }
        // A missing file is reported by the check of the contents.
        if let Ok(bytes) = read(&c.path) {
            files.insert(c.path.clone(), bytes);
        }
    }
    checked(dir, files)
}

/// The manifest and the files it lists, each checked against its SHA-256.
fn checked(file: &Path, mut files: BTreeMap<String, Vec<u8>>) -> Result<Package, String> {
    let manifest: Manifest = serde_json::from_slice(
        files
            .get(MANIFEST_FILE)
            .ok_or_else(|| format!("{} has no {MANIFEST_FILE}", file.display()))?,
    )
    .map_err(|e| format!("{MANIFEST_FILE}: {e}"))?;
    if manifest.format != FORMAT {
        return Err(format!(
            "{} isn't a file of recorded replies ({})",
            file.display(),
            manifest.format
        ));
    }
    if manifest.version > VERSION {
        return Err(format!(
            "{} was written by a newer Logos (format version {}); update Logos to import it",
            file.display(),
            manifest.version
        ));
    }
    for c in &manifest.contents {
        if !portable(&c.path) {
            return Err(format!(
                "{MANIFEST_FILE} names a file outside the zip: {}",
                c.path
            ));
        }
        match files.get(&c.path) {
            None => return Err(format!("{} is missing from {}", c.path, file.display())),
            Some(b) if sha256(b) != c.sha256 => {
                return Err(format!(
                    "{} in {} isn't what was exported (its SHA-256 differs)",
                    c.path,
                    file.display()
                ));
            }
            Some(_) => {}
        }
    }
    files.retain(|name, _| manifest.contents.iter().any(|c| &c.path == name));
    Ok(Package { manifest, files })
}

impl Package {
    /// How the folder `project` differs from the recorded model and input files: empty when
    /// it matches. Files outside the project are compared at their recorded path.
    pub fn differences(&self, project: &Path) -> Vec<String> {
        let mut out = Vec::new();
        for f in &self.manifest.files {
            let full = if Path::new(&f.path).is_absolute() {
                PathBuf::from(&f.path)
            } else {
                project.join(&f.path)
            };
            let now = crate::provenance::hash_for_role(&f.role, &full).ok();
            match (&f.sha256, &now) {
                (Some(_), None) => out.push(format!("{} is missing", f.path)),
                (None, Some(_)) => out.push(format!("{} was missing and now exists", f.path)),
                (Some(a), Some(b)) if a != b => out.push(format!("{} changed", f.path)),
                _ => {}
            }
        }
        out
    }

    /// Writes the model and input files the zip holds into `project`, which must not have
    /// them yet; for a zip exported with them.
    pub fn unpack_project(&self, project: &Path) -> Result<Vec<String>, String> {
        if !self.manifest.with_model {
            return Err("the file doesn't hold the model and input files".into());
        }
        let prefix = format!("{PROJECT_DIR}/");
        let mut written = Vec::new();
        for (name, bytes) in &self.files {
            let Some(rel) = name.strip_prefix(&prefix) else {
                continue;
            };
            let path = project.join(rel);
            if path.exists() {
                return Err(format!(
                    "{} exists; unpack the model into an empty folder",
                    path.display()
                ));
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            written.push(rel.to_owned());
        }
        Ok(written)
    }

    /// Writes a results folder in `out` for the model in `project` that `logos run --replay`
    /// replays. Refused, with what differs, when the model or an input file isn't the one
    /// recorded.
    pub fn import(&self, project: &Path, out: &Path) -> Result<PathBuf, String> {
        let differs = self.differences(project);
        if !differs.is_empty() {
            return Err(format!(
                "the model and input files in {} aren't the ones recorded, so the replies \
                 can't be replayed there: {}",
                project.display(),
                differs.join("; ")
            ));
        }
        if out.join(EXPERIMENT_FILE).exists() {
            return Err(format!("{} already holds results", out.display()));
        }
        self.complete()?;
        let mut meta: RunMeta = serde_json::from_slice(
            self.files
                .get(EXPERIMENT_FILE)
                .ok_or_else(|| format!("the file has no {EXPERIMENT_FILE}"))?,
        )
        .map_err(|e| format!("{EXPERIMENT_FILE}: {e}"))?;
        // Where this project's files are now.
        meta.project = project.to_owned();
        meta.model = project.join(&self.manifest.model);
        if let Some(f) = self.manifest.files.iter().find(|f| f.role == "experiments")
            && !Path::new(&f.path).is_absolute()
        {
            meta.setup_file = Some(project.join(&f.path));
        }
        std::fs::create_dir_all(out.join(RUNS_DIR)).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(out.join(logos_llm::record::LLM_DIR)).map_err(|e| e.to_string())?;
        for (name, bytes) in &self.files {
            // Run records stay in `runs/`; the calls go to the results folder's `llm/`.
            let to = if name.starts_with(&format!("{RUNS_DIR}/")) {
                name.clone()
            } else if let Some(file) = name.strip_prefix(&format!("{CALLS_DIR}/")) {
                format!("{}/{file}", logos_llm::record::LLM_DIR)
            } else {
                continue;
            };
            let path = out.join(to);
            std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        std::fs::write(
            out.join(EXPERIMENT_FILE),
            serde_json::to_vec_pretty(&meta).expect("JSON serializes"),
        )
        .map_err(|e| e.to_string())?;
        // It opens as any results folder does.
        ResultsDir::open(out).map_err(|e| e.to_string())?;
        Ok(out.to_owned())
    }

    /// Refuses a file that doesn't hold every run and call its manifest lists.
    fn complete(&self) -> Result<(), String> {
        let lines = |name: String| {
            self.files.get(&name).map_or(0, |bytes| {
                bytes
                    .split(|&b| b == b'\n')
                    .filter(|l| !l.trim_ascii().is_empty())
                    .count() as u64
            })
        };
        for r in &self.manifest.runs {
            let n = r.run;
            if !self.files.contains_key(&format!("{RUNS_DIR}/{n:06}.json")) {
                return Err(format!(
                    "the file is incomplete: it lists run {n} and has no record of it"
                ));
            }
            let held = lines(format!("{CALLS_DIR}/run-{n:06}.jsonl"));
            if held != r.calls {
                return Err(format!(
                    "the file is incomplete: it lists {} call(s) for run {n} and holds {held}",
                    r.calls
                ));
            }
        }
        let held = lines(format!("{CALLS_DIR}/outside-runs.jsonl"));
        if held != self.manifest.outside_runs {
            return Err(format!(
                "the file is incomplete: it lists {} call(s) outside runs and holds {held}",
                self.manifest.outside_runs
            ));
        }
        Ok(())
    }

    /// A run's recorded measurements, for comparing a replay with.
    pub fn measurements(&self, run: u64) -> Option<Value> {
        let bytes = self.files.get(&format!("{RUNS_DIR}/{run:06}.json"))?;
        let v: Value = serde_json::from_slice(bytes).ok()?;
        v.pointer("/result/measurements").cloned()
    }
}

#[cfg(test)]
mod tests;
