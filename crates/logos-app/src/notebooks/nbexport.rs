//! A notebook's export: what Logos knows about the results the
//! notebook reads, for the Methods section the front end writes (engine and versions, seeds,
//! each experiment's design, each data file's source and retrieval date, the paradigms swept,
//! the language model calls recorded, whether measuring changes a run), the results as CSV and
//! JSON and a data dictionary of their columns beside the notebook, and on request all of it
//! with the model and its data as an RO-Crate package.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use logos_bridge_client::protocol::NlValue;
use logos_experiment::results::{PARQUET_FILE, ResultsDir};
use logos_project::{PROJECT_FILE, Project};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::session::{AppError, AppResult};

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::new(e.to_string())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seeds {
    /// Runs whose seed Logos set before setup.
    pub by_logos: u64,
    /// Runs whose experiment sets `random-seed` itself.
    pub by_experiment: u64,
    /// Runs with no seed recorded.
    pub unknown: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmFacts {
    /// `record` or `replay`.
    pub mode: String,
    pub calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Calls per provider and model, as the recordings name them.
    pub models: Vec<(String, u64)>,
    /// For a replay, the results it replayed.
    pub replay_of: Option<String>,
    /// Agreement of the decisions with each baseline, as sentences;
    /// empty until the notebook analysis has measured it.
    pub agreement: Vec<String>,
    /// The decisions compared, and whose.
    pub agreement_decisions: u64,
    pub agreement_agent: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentFacts {
    pub name: String,
    /// The results folder, relative to the project.
    pub results: String,
    pub created: String,
    pub run_count: u64,
    pub saved_runs: u64,
    pub repetitions: Option<u64>,
    pub time_limit: Option<u64>,
    pub exit_condition: String,
    pub measured_every_step: Option<bool>,
    pub setup: String,
    pub go: String,
    /// The variables and the values the runs gave them.
    pub variables: Vec<(String, Vec<String>)>,
    pub metrics: Vec<String>,
    /// Variables that choose a decision rule (paradigm), with their values.
    pub paradigms: Vec<(String, Vec<String>)>,
    /// `NetLogo 7.0.4`, or `the Logos native engine (...)`.
    pub engine: String,
    pub logos_version: String,
    pub os: String,
    pub seeds: Seeds,
    pub llm: Option<LlmFacts>,
    /// Whether measuring changes a run (the check's result), as a sentence.
    pub measuring: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataFileFacts {
    pub path: String,
    pub role: String,
    pub description: Option<String>,
    pub source: Option<String>,
    pub retrieved: Option<String>,
    pub dictionary: Option<String>,
    pub sha256: Option<String>,
}

/// One column of the exported results.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryRow {
    pub experiment: String,
    pub column: String,
    /// `run`, `step`, `parameter` or `metric`.
    pub kind: String,
    /// `number`, `text` or `mixed`.
    pub value_type: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub distinct: usize,
    pub missing: usize,
    /// For a metric, when it was measured.
    pub measured: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportFacts {
    pub notebook: String,
    pub model: String,
    pub logos_version: String,
    pub experiments: Vec<ExperimentFacts>,
    pub data_files: Vec<DataFileFacts>,
    pub dictionary: Vec<DictionaryRow>,
    /// Files written beside the notebook, by name.
    pub written: Vec<String>,
    pub notes: Vec<String>,
}

/// The results folders a notebook reads: its data cells' `metadata.logos.data`.
pub fn data_folders(notebook_json: &str) -> Vec<String> {
    let nb: Json = serde_json::from_str(notebook_json).unwrap_or(Json::Null);
    let mut out: Vec<String> = Vec::new();
    for c in nb["cells"].as_array().into_iter().flatten() {
        if let Some(d) = c.pointer("/metadata/logos/data").and_then(Json::as_str)
            && !out.iter().any(|x| x == d)
        {
            out.push(d.to_owned());
        }
    }
    out
}

/// A CSV field, quoted when it needs to be.
fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn cell_text(v: &Option<NlValue>) -> String {
    match v {
        None => String::new(),
        Some(v) => crate::values::display(v, None),
    }
}

fn cell_json(v: &Option<NlValue>) -> Json {
    match v {
        None => Json::Null,
        Some(NlValue::Number(n)) => json!(n),
        Some(NlValue::Boolean(b)) => json!(b),
        Some(v) => Json::String(crate::values::display(v, None)),
    }
}

/// The results as CSV (a header row, then a row per measurement) and as a JSON array of
/// objects keyed by column.
pub fn results_tables(columns: &[String], rows: &[Vec<Option<NlValue>>]) -> (String, String) {
    let mut csv = columns
        .iter()
        .map(|c| csv_field(c))
        .collect::<Vec<_>>()
        .join(",");
    csv.push('\n');
    let mut objects = Vec::with_capacity(rows.len());
    for row in rows {
        csv.push_str(
            &row.iter()
                .map(|v| csv_field(&cell_text(v)))
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push('\n');
        let mut o = serde_json::Map::new();
        for (c, v) in columns.iter().zip(row) {
            o.insert(c.clone(), cell_json(v));
        }
        objects.push(Json::Object(o));
    }
    let json = serde_json::to_string_pretty(&Json::Array(objects)).unwrap_or_default();
    (csv, json)
}

/// A dictionary row for each column of the results.
pub fn dictionary_rows(
    experiment: &str,
    columns: &[String],
    rows: &[Vec<Option<NlValue>>],
    variables: &[String],
    metrics: &[String],
    measured: &str,
) -> Vec<DictionaryRow> {
    columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let kind = if c == "[run number]" {
                "run"
            } else if c == "[step]" {
                "step"
            } else if variables.iter().any(|v| v.eq_ignore_ascii_case(c)) {
                "parameter"
            } else if metrics.iter().any(|m| m == c) {
                "metric"
            } else {
                "other"
            };
            let (mut numbers, mut texts, mut missing) = (0usize, 0usize, 0usize);
            let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
            let mut distinct = std::collections::BTreeSet::new();
            for row in rows {
                match row.get(i) {
                    Some(Some(NlValue::Number(n))) => {
                        numbers += 1;
                        min = min.min(*n);
                        max = max.max(*n);
                        if distinct.len() < 10_000 {
                            distinct.insert(n.to_bits().to_string());
                        }
                    }
                    Some(Some(v)) => {
                        texts += 1;
                        if distinct.len() < 10_000 {
                            distinct.insert(crate::values::display(v, None));
                        }
                    }
                    _ => missing += 1,
                }
            }
            DictionaryRow {
                experiment: experiment.to_owned(),
                column: c.clone(),
                kind: kind.into(),
                value_type: match (numbers, texts) {
                    (_, 0) => "number",
                    (0, _) => "text",
                    _ => "mixed",
                }
                .into(),
                min: (numbers > 0).then_some(min),
                max: (numbers > 0).then_some(max),
                distinct: distinct.len(),
                missing,
                measured: (kind == "metric").then(|| measured.to_owned()),
            }
        })
        .collect()
}

pub fn dictionary_csv(rows: &[DictionaryRow]) -> String {
    let mut out = String::from(
        "experiment,column,kind,value type,min,max,distinct values,missing,measured\n",
    );
    let num = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
    for r in rows {
        out.push_str(
            &[
                csv_field(&r.experiment),
                csv_field(&r.column),
                r.kind.clone(),
                r.value_type.clone(),
                num(r.min),
                num(r.max),
                r.distinct.to_string(),
                r.missing.to_string(),
                csv_field(r.measured.as_deref().unwrap_or("")),
            ]
            .join(","),
        );
        out.push('\n');
    }
    out
}

/// The project a model is in: `logos.toml`, else the one Logos assumes for the folder.
fn project_of(project_dir: &Path, model: &Path) -> Option<Project> {
    if project_dir.join(PROJECT_FILE).is_file() {
        Project::open(project_dir).ok()
    } else {
        model.file_name().and_then(|m| {
            logos_project::detect::detected_project(project_dir, &m.to_string_lossy()).ok()
        })
    }
}

/// The data files of the project, with what their dictionaries say.
fn data_files(project_dir: &Path, model: &Path) -> Vec<DataFileFacts> {
    let Some(project) = project_of(project_dir, model) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for f in project.files().unwrap_or_default() {
        if f.role != logos_project::Role::Input {
            continue;
        }
        let dict_text = f
            .dictionary
            .as_ref()
            .and_then(|d| std::fs::read_to_string(project_dir.join(d)).ok());
        let doc: Option<toml_edit::DocumentMut> = dict_text.as_deref().and_then(|t| t.parse().ok());
        let field = |k: &str| -> Option<String> {
            doc.as_ref()
                .and_then(|d| d.get(k))
                .and_then(|i| i.as_str())
                .map(str::to_owned)
        };
        out.push(DataFileFacts {
            path: f.path.clone(),
            role: f.role.as_str().to_owned(),
            description: f.description.clone().or_else(|| field("description")),
            source: field("source"),
            retrieved: field("retrieved"),
            dictionary: f.dictionary.clone(),
            sha256: logos_experiment::provenance::hash_file(&project_dir.join(&f.path)).ok(),
        });
    }
    out
}

/// The language model calls of a results folder, from its run records and recordings.
fn llm_facts(results: &ResultsDir) -> Option<LlmFacts> {
    let saved = results.saved().ok()?;
    let mut facts: Option<LlmFacts> = None;
    for r in saved.iter().filter_map(|s| s.record.as_ref()?.llm.as_ref()) {
        let f = facts.get_or_insert_with(|| LlmFacts {
            mode: r.mode.clone(),
            replay_of: r.replay_of.clone(),
            ..LlmFacts::default()
        });
        f.calls += r.calls;
        f.input_tokens += r.input_tokens;
        f.output_tokens += r.output_tokens;
    }
    let f = facts.as_mut()?;
    let mut models: BTreeMap<String, u64> = BTreeMap::new();
    let dir = results.path().join(logos_llm::record::LLM_DIR);
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let Ok(text) = std::fs::read_to_string(e.path()) else {
            continue;
        };
        for line in text.lines() {
            let Ok(v) = serde_json::from_str::<Json>(line) else {
                continue;
            };
            let provider = v["provider"].as_str().unwrap_or("").to_owned();
            let model = v["model"]
                .as_str()
                .or_else(|| v.pointer("/request/model").and_then(Json::as_str))
                .unwrap_or("unknown model");
            let name = if provider.is_empty() {
                model.to_owned()
            } else {
                format!("{provider} {model}")
            };
            *models.entry(name).or_default() += 1;
        }
    }
    f.models = models.into_iter().collect();
    if let Some(a) = logos_llm::agreement::Agreement::read(results.path()) {
        f.agreement = a.lines(None);
        f.agreement_decisions = a.decisions;
        f.agreement_agent = a.agent_type;
    }
    facts
}

/// Reads what the notebook's results say, and writes the results and the dictionary beside
/// the notebook: `<name>-results.csv` and `.json` (with the experiment's folder in the name
/// when the notebook reads several), and `<name>-dictionary.csv`.
pub fn prepare(project_dir: &Path, model: &Path, notebook: &Path) -> AppResult<ExportFacts> {
    let text = std::fs::read_to_string(notebook).map_err(err)?;
    let stem = notebook
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "notebook".into());
    let out_dir = notebook.parent().unwrap_or(project_dir).to_path_buf();
    let model_text = std::fs::read_to_string(model).unwrap_or_default();
    let mut facts = ExportFacts {
        notebook: notebook
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        model: model
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        logos_version: env!("CARGO_PKG_VERSION").to_owned(),
        data_files: data_files(project_dir, model),
        ..ExportFacts::default()
    };
    let folders = data_folders(&text);
    if folders.is_empty() {
        facts.notes.push(
            "The notebook doesn't read an experiment's results, so there are no results or \
             experiment design to export."
                .into(),
        );
    }
    let several = folders.len() > 1;
    for folder in &folders {
        let dir = project_dir.join(folder);
        let results = match ResultsDir::open(&dir) {
            Ok(r) => r,
            Err(e) => {
                facts.notes.push(format!("{folder}: {e}"));
                continue;
            }
        };
        let meta = &results.meta;
        let def =
            logos_experiment::behaviorspace::find_experiment_full(&model_text, &meta.experiment)
                .ok();
        let saved = results.saved().unwrap_or_default();
        let mut seeds = Seeds::default();
        for s in &saved {
            match &s.record {
                Some(r) if r.random_seed.is_some() => seeds.by_experiment += 1,
                Some(r) if r.seed.is_some() => seeds.by_logos += 1,
                _ => seeds.unknown += 1,
            }
        }
        let values_of = |name: &str| -> Vec<String> {
            let mut vals: Vec<String> = Vec::new();
            for s in &saved {
                if let Some(x) = s
                    .result
                    .settings
                    .iter()
                    .find(|x| x.name.eq_ignore_ascii_case(name))
                    && !vals.contains(&x.cell.text)
                {
                    vals.push(x.cell.text.clone());
                }
            }
            if vals.is_empty()
                && let Some(d) = &def
                && let Some(v) = d
                    .variables
                    .iter()
                    .find(|v| v.name.eq_ignore_ascii_case(name))
            {
                vals = v.values.clone();
            }
            vals
        };
        let variables: Vec<(String, Vec<String>)> = meta
            .variables
            .iter()
            .map(|v| (v.clone(), values_of(v)))
            .collect();
        let paradigms = variables
            .iter()
            .filter(|(n, _)| n.to_ascii_lowercase().contains("paradigm"))
            .cloned()
            .collect();
        let provenance = meta.provenance.as_ref();
        let engine = match provenance.map(|p| p.engine_name()) {
            Some(e) if e == "native" => format!(
                "the Logos native engine ({}; it runs NetLogo {} models)",
                meta.netlogo_version,
                provenance
                    .and_then(|p| p.tool_version.clone())
                    .unwrap_or_else(|| "7.0.4".into())
            ),
            _ => format!("NetLogo {}", meta.netlogo_version),
        };
        let every = def.as_ref().map(|d| d.run_metrics_every_step);
        let measured = match every {
            Some(true) => "after setup and after every step",
            Some(false) => "at the end of each run",
            None => "",
        };
        let name = &meta.experiment;
        facts.experiments.push(ExperimentFacts {
            name: name.clone(),
            results: folder.clone(),
            created: meta.created.clone(),
            run_count: meta.run_count,
            saved_runs: saved.len() as u64,
            repetitions: def.as_ref().map(|d| d.repetitions),
            time_limit: def.as_ref().map(|d| d.time_limit),
            exit_condition: def
                .as_ref()
                .map(|d| d.exit_condition.clone())
                .unwrap_or_default(),
            measured_every_step: every,
            setup: def.as_ref().map(|d| d.setup.clone()).unwrap_or_default(),
            go: def.as_ref().map(|d| d.go.clone()).unwrap_or_default(),
            variables,
            metrics: meta.metrics.clone(),
            paradigms,
            engine,
            logos_version: provenance
                .map(|p| p.logos_version.clone())
                .unwrap_or_default(),
            os: provenance
                .map(|p| format!("{} ({})", p.os, p.arch))
                .unwrap_or_default(),
            seeds,
            llm: llm_facts(&results),
            measuring: meta.measuring.as_ref().map(|m| m.sentence()),
        });
        let parquet = dir.join(PARQUET_FILE);
        if !parquet.is_file() {
            facts.notes.push(format!(
                "{folder} has no {PARQUET_FILE}, so its results weren't exported as CSV and JSON."
            ));
            continue;
        }
        let rb = logos_experiment::parquet::read_parquet(&parquet).map_err(err)?;
        let (csv, json) = results_tables(&rb.columns, &rb.rows);
        let base = if several {
            format!(
                "{stem}-results-{}",
                Path::new(folder)
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.clone())
            )
        } else {
            format!("{stem}-results")
        };
        for (ext, body) in [("csv", csv), ("json", json)] {
            let file = format!("{base}.{ext}");
            crate::settings::write_atomically(&out_dir.join(&file), body.as_bytes())
                .map_err(err)?;
            facts.written.push(file);
        }
        facts.dictionary.extend(dictionary_rows(
            name,
            &rb.columns,
            &rb.rows,
            &meta.variables,
            &meta.metrics,
            measured,
        ));
    }
    if !facts.dictionary.is_empty() {
        let file = format!("{stem}-dictionary.csv");
        crate::settings::write_atomically(
            &out_dir.join(&file),
            dictionary_csv(&facts.dictionary).as_bytes(),
        )
        .map_err(err)?;
        facts.written.push(file);
    }
    Ok(facts)
}

/// Writes the HTML the front end made beside the notebook, as `<name>.html`.
pub fn write_html(notebook: &Path, html: &str) -> AppResult<PathBuf> {
    let file = notebook.with_extension("html");
    crate::settings::write_atomically(&file, html.as_bytes()).map_err(err)?;
    Ok(file)
}

fn media_type(path: &str) -> &'static str {
    match Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .as_deref()
    {
        Some("csv") => "text/csv",
        Some("json") => "application/json",
        Some("html") => "text/html",
        Some("ipynb") => "application/x-ipynb+json",
        Some("nlogox") => "application/xml",
        Some("parquet") => "application/vnd.apache.parquet",
        Some("toml") => "application/toml",
        Some("txt") => "text/plain",
        _ => "application/octet-stream",
    }
}

/// The RO-Crate 1.1 metadata for the files in the package (paths inside it).
pub fn crate_metadata(facts: &ExportFacts, files: &[(String, String)]) -> Json {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut graph = vec![
        json!({
            "@id": "ro-crate-metadata.json",
            "@type": "CreativeWork",
            "conformsTo": { "@id": "https://w3id.org/ro/crate/1.1" },
            "about": { "@id": "./" },
        }),
        json!({
            "@id": "./",
            "@type": "Dataset",
            "name": format!("{}: {}", facts.model, facts.notebook),
            "description": format!(
                "The model {}, its data, the results of {} and the notebook {} that analyses them, exported by Logos {}.",
                facts.model,
                if facts.experiments.is_empty() { "its experiments".to_owned() } else {
                    facts.experiments.iter().map(|e| e.name.clone()).collect::<Vec<_>>().join(", ")
                },
                facts.notebook,
                facts.logos_version
            ),
            "datePublished": today,
            "hasPart": files.iter().map(|(p, _)| json!({ "@id": p })).collect::<Vec<_>>(),
        }),
        json!({
            "@id": "#logos",
            "@type": "SoftwareApplication",
            "name": "Logos",
            "version": facts.logos_version,
        }),
    ];
    for (path, description) in files {
        graph.push(json!({
            "@id": path,
            "@type": "File",
            "name": Path::new(path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
            "description": description,
            "encodingFormat": media_type(path),
        }));
    }
    for e in &facts.experiments {
        graph.push(json!({
            "@id": format!("#experiment-{}", e.name),
            "@type": "CreateAction",
            "name": format!("Experiment {}", e.name),
            "description": format!("{} runs on {}", e.run_count, e.engine),
            "instrument": [{ "@id": format!("model/{}", facts.model) }, { "@id": "#logos" }],
            "result": files.iter()
                .filter(|(p, _)| p.starts_with(&format!("{}/", e.results)))
                .map(|(p, _)| json!({ "@id": p }))
                .collect::<Vec<_>>(),
            "endTime": e.created,
        }));
    }
    json!({ "@context": "https://w3id.org/ro/crate/1.1/context", "@graph": graph })
}

/// Packs the model, its data files and dictionaries, the notebook, its export and each
/// results folder's record and results into `<name>-ro-crate.zip` beside the notebook.
pub fn write_crate(
    project_dir: &Path,
    model: &Path,
    notebook: &Path,
    facts: &ExportFacts,
) -> AppResult<PathBuf> {
    let out_dir = notebook.parent().unwrap_or(project_dir);
    let stem = notebook
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "notebook".into());
    // (path in the package, file on disk, description)
    let mut parts: Vec<(String, PathBuf, String)> = vec![
        (
            format!("model/{}", facts.model),
            model.to_path_buf(),
            "The NetLogo model".into(),
        ),
        (
            facts.notebook.clone(),
            notebook.to_path_buf(),
            "The Jupyter notebook".into(),
        ),
    ];
    let html = notebook.with_extension("html");
    if html.is_file() {
        parts.push((
            format!("{stem}.html"),
            html,
            "The notebook with its results and a Methods section".into(),
        ));
    }
    for w in &facts.written {
        parts.push((
            w.clone(),
            out_dir.join(w),
            if w.ends_with("dictionary.csv") {
                "A data dictionary of the results' columns".into()
            } else {
                "The experiment's results".into()
            },
        ));
    }
    for d in &facts.data_files {
        parts.push((
            format!("model/{}", d.path),
            project_dir.join(&d.path),
            d.description
                .clone()
                .unwrap_or_else(|| "A data file the model reads".into()),
        ));
        if let Some(dict) = &d.dictionary {
            parts.push((
                format!("model/{dict}"),
                project_dir.join(dict),
                format!("The data dictionary of {}", d.path),
            ));
        }
    }
    if project_dir.join(PROJECT_FILE).is_file() {
        parts.push((
            format!("model/{PROJECT_FILE}"),
            project_dir.join(PROJECT_FILE),
            "The Logos project file".into(),
        ));
    }
    for e in &facts.experiments {
        let dir = project_dir.join(&e.results);
        for f in [
            logos_experiment::results::EXPERIMENT_FILE,
            PARQUET_FILE,
            logos_experiment::results::TABLE_FILE,
        ] {
            if dir.join(f).is_file() {
                parts.push((
                    format!("{}/{f}", e.results),
                    dir.join(f),
                    format!("Experiment {}: {f}", e.name),
                ));
            }
        }
    }
    parts.retain(|(_, disk, _)| disk.is_file());
    parts.dedup_by(|a, b| a.0 == b.0);
    let listed: Vec<(String, String)> = parts
        .iter()
        .map(|(p, _, d)| (p.clone(), d.clone()))
        .collect();
    let metadata = serde_json::to_string_pretty(&crate_metadata(facts, &listed)).map_err(err)?;
    let file = out_dir.join(format!("{stem}-ro-crate.zip"));
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut buf);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        w.start_file("ro-crate-metadata.json", options)
            .map_err(err)?;
        w.write_all(metadata.as_bytes()).map_err(err)?;
        for (path, disk, _) in &parts {
            let bytes = std::fs::read(disk).map_err(err)?;
            // The writer guard: nothing with an instructor's answer keys goes in a crate.
            logos_nlogox::outbound::ensure_clean(path, &bytes).map_err(err)?;
            w.start_file(path.as_str(), options).map_err(err)?;
            w.write_all(&bytes).map_err(err)?;
        }
        w.finish().map_err(err)?;
    }
    crate::settings::write_atomically(&file, buf.get_ref()).map_err(err)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_results_go_out_as_csv_json_and_a_dictionary() {
        let columns: Vec<String> = ["[run number]", "rule", "[step]", "count sheep"]
            .map(String::from)
            .to_vec();
        let rows = vec![
            vec![
                Some(NlValue::Number(1.0)),
                Some(NlValue::String("a, b".into())),
                Some(NlValue::Number(0.0)),
                Some(NlValue::Number(10.0)),
            ],
            vec![
                Some(NlValue::Number(1.0)),
                Some(NlValue::String("a, b".into())),
                Some(NlValue::Number(1.0)),
                None,
            ],
        ];
        let (csv, json) = results_tables(&columns, &rows);
        assert_eq!(
            csv.lines().next(),
            Some("[run number],rule,[step],count sheep")
        );
        assert_eq!(csv.lines().nth(1), Some("1,\"a, b\",0,10"));
        assert_eq!(csv.lines().nth(2), Some("1,\"a, b\",1,"));
        let v: Json = serde_json::from_str(&json).unwrap();
        assert_eq!(v[0]["count sheep"], 10.0);
        assert_eq!(v[0]["rule"], "a, b");
        assert!(v[1]["count sheep"].is_null());
        let d = dictionary_rows(
            "e",
            &columns,
            &rows,
            &["rule".into()],
            &["count sheep".into()],
            "at the end of each run",
        );
        let kinds: Vec<&str> = d.iter().map(|r| r.kind.as_str()).collect();
        assert_eq!(kinds, ["run", "parameter", "step", "metric"]);
        assert_eq!(d[3].min, Some(10.0));
        assert_eq!(d[3].missing, 1);
        assert_eq!(d[1].value_type, "text");
        assert_eq!(d[3].measured.as_deref(), Some("at the end of each run"));
        assert!(
            dictionary_csv(&d)
                .contains("e,count sheep,metric,number,10,10,1,1,at the end of each run")
        );
    }

    #[test]
    fn data_folders_come_from_the_data_cells() {
        let nb = json!({ "cells": [
            { "cell_type": "code", "metadata": { "logos": { "data": "results/a" } }, "source": "" },
            { "cell_type": "markdown", "metadata": {}, "source": "" },
            { "cell_type": "code", "metadata": { "logos": { "data": "results/a" } }, "source": "" },
            { "cell_type": "code", "metadata": { "logos": { "data": "results/b" } }, "source": "" },
        ]});
        assert_eq!(
            data_folders(&nb.to_string()),
            vec!["results/a", "results/b"]
        );
    }

    #[test]
    fn the_crate_lists_every_file_and_the_experiments() {
        let facts = ExportFacts {
            notebook: "n.ipynb".into(),
            model: "m.nlogox".into(),
            logos_version: "0.0.0".into(),
            experiments: vec![ExperimentFacts {
                name: "e".into(),
                results: "results/e-1".into(),
                run_count: 4,
                engine: "NetLogo 7.0.4".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let files = vec![
            ("model/m.nlogox".to_owned(), "The NetLogo model".to_owned()),
            ("results/e-1/results.parquet".to_owned(), "r".to_owned()),
        ];
        let m = crate_metadata(&facts, &files);
        let graph = m["@graph"].as_array().unwrap();
        assert_eq!(graph[1]["hasPart"].as_array().unwrap().len(), 2);
        assert!(
            graph
                .iter()
                .any(|g| g["@id"] == "results/e-1/results.parquet"
                    && g["encodingFormat"] == "application/vnd.apache.parquet")
        );
        let action = graph.iter().find(|g| g["@type"] == "CreateAction").unwrap();
        assert_eq!(action["result"][0]["@id"], "results/e-1/results.parquet");
    }
}
