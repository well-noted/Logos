//! The evidence as an RO-Crate (RO-Crate 1.3) in the Process Run Crate profile (0.6): one
//! `CreateAction` per run, with the tool that ran it as its `instrument`, the model and the
//! files it read as its `object` (with the seed), and the run's record and recorded calls as
//! its `result`. Every file of the crate is a `File` with its size, type and SHA-256.
//!
//! In a package in CoMSES's layout the crate is `results/ro-crate-metadata.json` and describes
//! the results folder; the model and inputs are outside it, in `code/` and `data/`, so they are
//! named by their package path and hash. In the RO-Crate package the crate is at the root and
//! describes every file.

use std::path::Path;

use logos_experiment::provenance::RunRecord;
use logos_experiment::results::{EXPERIMENT_FILE, RUNS_DIR, RunMeta};
use serde_json::{Value, json};

use crate::describe::{Description, license_url};

pub const FILE: &str = "ro-crate-metadata.json";
pub const SPEC: &str = "https://w3id.org/ro/crate/1.3";
pub const CONTEXT: &str = "https://w3id.org/ro/crate/1.3/context";
pub const PROFILE: &str = "https://w3id.org/ro/wfrun/process/0.6";
/// The Workflow Run RO-Crate's term for a file's SHA-256, which RO-Crate itself lacks.
pub const SHA256_TERM: &str = "https://w3id.org/ro/terms/workflow-run#sha256";
/// Logos's public repository, as the README names it: the native engine's address.
pub const LOGOS_URL: &str = "https://github.com/well-noted/Logos";

/// A file inside the crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateFile {
    /// Relative to the crate's root, with `/`.
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
    /// Whether it is one of the results (which carry the results' license).
    pub result: bool,
    /// What the file is, in a sentence.
    pub description: String,
}

/// Where a file a run read is, seen from the crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// In the crate, at this path.
    Inside(String),
    /// In the package but outside the crate, at this package path.
    Outside(String),
    /// Not in the package.
    Missing,
}

/// A recorded run of the model in the crate (its reference recording or a run kept in Logos), described as a dataset of its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSet {
    /// Its folder in the crate, ending in `/`.
    pub id: String,
    pub name: String,
    /// When it was kept (a kept run).
    pub created: Option<String>,
    /// Its settings, seed and steps in plain words.
    pub description: String,
    /// Its files' ids in the crate.
    pub parts: Vec<String>,
    /// The stamp of the model it was made from (the SHA-256 of the model's text without its view comment lines).
    pub model_sha256: Option<String>,
    /// The stamp's version.
    pub stamp: u64,
}

/// One run, as its record in the package says.
#[derive(Debug, Clone)]
pub struct Run {
    pub record: RunRecord,
    /// The run's file, relative to the crate root.
    pub file: String,
    /// Its recorded calls, when the package has them.
    pub calls: Option<String>,
}

/// One experiment's results folder in the package.
#[derive(Debug, Clone)]
pub struct Experiment {
    /// Its folder, relative to the crate root, ending in `/`.
    pub dir: String,
    pub meta: RunMeta,
    pub runs: Vec<Run>,
}

/// Reads the experiments in `results` (a package's results folder on disk), whose crate path
/// starts with `prefix` (`results/` or empty).
pub fn experiments(results: &Path, prefix: &str) -> Result<Vec<Experiment>, String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(results) else {
        return Ok(out);
    };
    let mut dirs: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join(EXPERIMENT_FILE).is_file())
        .collect();
    dirs.sort();
    for dir in dirs {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let read =
            |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
        let meta: RunMeta = serde_json::from_str(&read(&dir.join(EXPERIMENT_FILE))?)
            .map_err(|e| format!("{name}/{EXPERIMENT_FILE}: {e}"))?;
        let mut runs = Vec::new();
        if let Ok(files) = std::fs::read_dir(dir.join(RUNS_DIR)) {
            let mut files: Vec<_> = files.filter_map(Result::ok).map(|e| e.path()).collect();
            files.sort();
            for f in files {
                if f.extension().is_none_or(|x| x != "json") {
                    continue;
                }
                let v: Value = serde_json::from_str(&read(&f)?)
                    .map_err(|e| format!("{}: {e}", f.display()))?;
                let Some(record) = v.get("record") else {
                    continue;
                };
                let record: RunRecord = serde_json::from_value(record.clone())
                    .map_err(|e| format!("{}: {e}", f.display()))?;
                let file_name = f.file_name().unwrap().to_string_lossy().into_owned();
                let calls = format!("calls/run-{:06}.jsonl", record.run_number);
                runs.push(Run {
                    file: format!("{prefix}{name}/{RUNS_DIR}/{file_name}"),
                    calls: dir
                        .join(&calls)
                        .is_file()
                        .then(|| format!("{prefix}{name}/{calls}")),
                    record,
                });
            }
        }
        out.push(Experiment {
            dir: format!("{prefix}{name}/"),
            meta,
            runs,
        });
    }
    Ok(out)
}

/// A file's media type, by its name.
pub fn encoding_format(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "json" => "application/json",
        "jsonl" => "application/x-ndjson",
        "csv" => "text/csv",
        "md" => "text/markdown",
        "txt" | "nls" | "" => "text/plain",
        "nlogox" | "xml" => "application/xml",
        "nlogo" => "text/plain",
        "py" => "text/x-python",
        "r" => "text/x-r",
        "toml" => "application/toml",
        "cff" | "yml" | "yaml" => "application/yaml",
        "parquet" => "application/vnd.apache.parquet",
        "zip" => "application/zip",
        "png" => "image/png",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

fn person(p: &crate::describe::Person, i: usize) -> Value {
    let mut v = json!({
        "@id": p.orcid_url().unwrap_or_else(|| format!("#author-{}", i + 1)),
        "@type": "Person",
        "name": p.name,
    });
    if let Some(o) = &p.orcid {
        v["identifier"] = json!(o);
    }
    v
}

fn license_entity(l: &str) -> Value {
    json!({
        "@id": license_url(l),
        "@type": "CreativeWork",
        "name": l,
        "identifier": l,
        "description": format!("The license {l}; its text is at {}.", license_url(l)),
    })
}

/// A finished run's status, as Process Run Crate writes it: schema.org's term, as a string.
const COMPLETED: &str = "http://schema.org/CompletedActionStatus";

/// RO-Crate 1.3 asks for a one-element list as its element, in every entity.
fn compact(graph: &mut [Value]) {
    for e in graph {
        if let Some(o) = e.as_object_mut() {
            for v in o.values_mut() {
                if let Some([one]) = v.as_array().map(Vec::as_slice) {
                    *v = one.clone();
                }
            }
        }
    }
}

/// The crate's metadata. `name` and `description` are the root's; `resolve` says where a
/// file a run read (by its path in the project) is.
pub fn metadata(
    d: &Description,
    name: &str,
    description: &str,
    files: &[CrateFile],
    experiments: &[Experiment],
    resolve: &dyn Fn(&str) -> Place,
    runs: &[RunSet],
) -> Value {
    let mut graph: Vec<Value> = Vec::new();
    let mut extra: Vec<Value> = Vec::new();
    let mut have = std::collections::BTreeSet::new();
    let mut add = |extra: &mut Vec<Value>, v: Value| {
        let id = v["@id"].as_str().unwrap_or_default().to_owned();
        if have.insert(id) {
            extra.push(v);
        }
    };
    graph.push(json!({
        "@id": FILE,
        "@type": "CreativeWork",
        "conformsTo": {"@id": SPEC},
        "about": {"@id": "./"},
    }));
    let model_place = resolve(&d.model);
    let language = json!({
        "@id": "#netlogo-language",
        "@type": "ComputerLanguage",
        "name": d.tool,
        "version": d.tool_version,
        "url": "https://ccl.northwestern.edu/netlogo/",
    });
    let mut root = json!({
        "@id": "./",
        "@type": "Dataset",
        "name": name,
        "description": description,
        "datePublished": d.date,
        "version": d.version,
        "conformsTo": [{"@id": PROFILE}],
        "hasPart": files.iter().map(|f| json!({"@id": f.path})).collect::<Vec<_>>(),
    });
    if !d.authors.is_empty() {
        root["author"] = d
            .authors
            .iter()
            .enumerate()
            .map(|(i, a)| json!({"@id": person(a, i)["@id"]}))
            .collect();
    }
    if !d.keywords.is_empty() {
        root["keywords"] = json!(d.keywords.join(", "));
    }
    // The root's license is the model's when the crate holds the model, else the results'.
    let root_license = match model_place {
        Place::Inside(_) => d.license.as_ref(),
        _ => d.results_license.as_ref(),
    };
    if let Some(l) = root_license {
        root["license"] = json!({"@id": license_url(l)});
    }
    let mut actions = Vec::new();

    for f in files {
        let mut v = json!({
            "@id": f.path,
            "@type": "File",
            "name": Path::new(&f.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            "contentSize": f.bytes.to_string(),
            "encodingFormat": encoding_format(&f.path),
            "description": f.description,
            "sha256": f.sha256,
        });
        if matches!(&model_place, Place::Inside(p) if *p == f.path) {
            v["@type"] = json!(["File", "SoftwareSourceCode"]);
            v["programmingLanguage"] = json!({"@id": "#netlogo-language"});
            v["version"] = json!(d.version);
            if let Some(l) = &d.license {
                v["license"] = json!({"@id": license_url(l)});
            }
        } else if f.result
            && let Some(l) = &d.results_license
        {
            v["license"] = json!({"@id": license_url(l)});
        }
        graph.push(v);
    }

    for r in runs {
        let mut v = json!({
            "@id": r.id,
            "@type": "Dataset",
            "name": r.name,
            "description": r.description,
            "hasPart": r.parts.iter().map(|p| json!({"@id": p})).collect::<Vec<_>>(),
        });
        if let Some(c) = &r.created {
            v["dateCreated"] = json!(c);
        }
        if let Place::Inside(m) = &model_place {
            v["isBasedOn"] = json!({"@id": m});
        }
        if let Some(sha) = &r.model_sha256 {
            let pid = format!(
                "#{}-model-sha256",
                r.id.trim_end_matches('/')
                    .replace(['/', ' ', ':', '\\'], "-")
            );
            v["additionalProperty"] = json!({"@id": pid});
            add(
                &mut extra,
                json!({
                    "@id": pid,
                    "@type": "PropertyValue",
                    "name": "model_sha256",
                    "value": sha,
                    "description": if r.stamp >= 2 {
                        "Logos's model stamp, version 2, of the model the run was made from: the SHA-256 of what can change its results (its code with the files it includes, comments kept and 3D view comment lines left out; its widgets' variables, values, ranges, choices and code; and the data files it reads, by their SHA-256), without its Info tab or its widgets' places and labels.".to_owned()
                    } else {
                        format!("Logos's model stamp, version {}, of the model the run was made from: the SHA-256 of the model file's text with plain line endings and its 3D view comment lines left out.", r.stamp)
                    },
                }),
            );
        }
        if let Some(parts) = root["hasPart"].as_array_mut() {
            parts.push(json!({"@id": r.id}));
        }
        graph.push(v);
    }

    let hash_of = |p: &str| files.iter().find(|f| f.path == p).map(|f| f.sha256.clone());
    for e in experiments {
        let identity = e
            .meta
            .provenance
            .as_ref()
            .map(|p| p.engine_identity())
            .unwrap_or_else(|| {
                logos_experiment::provenance::EngineIdentity::from_label(&e.meta.netlogo_version)
            });
        let label = &e.meta.netlogo_version;
        let instrument = if identity.engine == "native" {
            json!({
                "@id": format!("#logos-native-engine-{label}"),
                "@type": "SoftwareApplication",
                "name": "Logos native engine",
                // RO-Crate 1.3 requires `version` and `url` of a SoftwareApplication, and
                // Process Run Crate asks for `version` or `softwareVersion`, not both.
                "version": label,
                "url": LOGOS_URL,
                "description": format!(
                    "Logos's engine for {} {} models, which gives NetLogo's results.",
                    identity.tool, identity.tool_version
                ),
            })
        } else {
            json!({
                "@id": format!("#netlogo-{label}"),
                "@type": "SoftwareApplication",
                "name": "NetLogo",
                "version": label,
                "url": "https://ccl.northwestern.edu/netlogo/",
            })
        };
        let instrument_id = instrument["@id"].clone();
        let instrument_name = instrument["name"].as_str().unwrap_or_default().to_owned();
        add(&mut extra, instrument);
        for r in &e.runs {
            let rec = &r.record;
            let id = format!(
                "#run-{}-{}",
                e.dir.trim_end_matches('/').replace('/', "-"),
                rec.run_number
            );
            let mut object = Vec::new();
            for f in &rec.provenance.files {
                let entity = match resolve(&f.path) {
                    Place::Inside(p) => {
                        if f.sha256.is_some() && hash_of(&p) != f.sha256 {
                            // The package's copy differs from what the run read: name what it
                            // read instead, by its hash.
                            missing_entity(
                                &f.path,
                                &f.role,
                                f.sha256.as_deref(),
                                "A different version of this file is in the package.",
                            )
                        } else {
                            object.push(json!({"@id": p}));
                            continue;
                        }
                    }
                    Place::Outside(p) => {
                        let mut v = outside_entity(&p, &f.path, &f.role, f.sha256.as_deref());
                        if let (true, Some(l)) = (f.role == "model", &d.license) {
                            v["license"] = json!({"@id": license_url(l)});
                        }
                        v
                    }
                    Place::Missing => missing_entity(
                        &f.path,
                        &f.role,
                        f.sha256.as_deref(),
                        "Not in this package.",
                    ),
                };
                object.push(json!({"@id": entity["@id"]}));
                add(&mut extra, entity);
            }
            let seed = rec
                .seed
                .map(|s| s.to_string())
                .or_else(|| rec.random_seed.clone());
            if let Some(s) = &seed {
                let sid = format!("{id}-seed");
                add(
                    &mut extra,
                    json!({"@id": sid, "@type": "PropertyValue", "name": "random-seed", "value": s}),
                );
                object.push(json!({"@id": sid}));
            }
            let mut result = vec![json!({"@id": r.file})];
            if let Some(c) = &r.calls {
                result.push(json!({"@id": c}));
            }
            actions.push(json!({"@id": id}));
            extra.push(json!({
                "@id": id,
                "@type": "CreateAction",
                "name": format!("Run {} of experiment {}", rec.run_number, e.meta.experiment),
                "description": format!(
                    "Run {} of experiment {} on {} {label}{}.",
                    rec.run_number,
                    e.meta.experiment,
                    instrument_name,
                    seed.as_deref().map(|s| format!(", from seed {s}")).unwrap_or_default()
                ),
                "instrument": {"@id": instrument_id},
                "object": object,
                "result": result,
                "startTime": rec.started,
                "endTime": rec.ended,
                "actionStatus": COMPLETED,
            }));
        }
    }
    if !actions.is_empty() {
        root["mentions"] = json!(actions);
    }
    graph.insert(1, root);
    graph.push(json!({
        "@id": PROFILE,
        // RO-Crate 1.3: what the root `conformsTo` names must be a Profile.
        "@type": ["CreativeWork", "Profile"],
        "name": "Process Run Crate",
        "version": "0.6",
    }));
    // The language is named by the model's entity, which only a crate holding the model has.
    if matches!(model_place, Place::Inside(_)) {
        graph.push(language);
    }
    for (i, a) in d.authors.iter().enumerate() {
        graph.push(person(a, i));
    }
    let mut licenses: Vec<&String> = d.license.iter().chain(d.results_license.iter()).collect();
    licenses.dedup();
    for l in licenses {
        graph.push(license_entity(l));
    }
    graph.extend(extra);
    compact(&mut graph);
    json!({
        "@context": [CONTEXT, {"sha256": SHA256_TERM}],
        "@graph": graph,
    })
}

fn outside_entity(package_path: &str, project_path: &str, role: &str, sha: Option<&str>) -> Value {
    // A plain CreativeWork: RO-Crate 1.3 takes code with a language for a script, which must
    // be a File, and a File must be in the crate.
    let mut v = json!({
        "@id": format!("#package/{package_path}"),
        "@type": "CreativeWork",
        "name": package_path,
        "alternateName": project_path,
        "encodingFormat": encoding_format(package_path),
        "description": format!("In this package at {package_path}, outside the results folder this crate describes; the run read it as {project_path} ({role})."),
    });
    if let Some(h) = sha {
        v["sha256"] = json!(h);
    }
    v
}

fn missing_entity(project_path: &str, role: &str, sha: Option<&str>, why: &str) -> Value {
    let key = sha
        .map(|h| h[..h.len().min(16)].to_owned())
        .unwrap_or_else(|| "missing".into());
    let mut v = json!({
        "@id": format!("#read-{key}-{}", project_path.replace(['/', ' ', ':', '\\'], "-")),
        "@type": "CreativeWork",
        "name": project_path,
        "description": format!("The run read {project_path} ({role}). {why}"),
    });
    if let Some(h) = sha {
        v["sha256"] = json!(h);
    }
    v
}
