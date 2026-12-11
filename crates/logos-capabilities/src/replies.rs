//! A recorded experiment's language model replies as one file, and back:
//! `experiment.export_replies` and `experiment.import_replies`, as `logos replies` does them.
//! The format is `docs/replies-format.md`.

use logos_experiment::replies;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{CallError, Capability, Category, Context};

pub(crate) fn entries() -> Vec<crate::Entry> {
    vec![
        crate::entry::<ExportReplies>(),
        crate::entry::<ImportReplies>(),
    ]
}

fn failed(e: impl std::fmt::Display) -> CallError {
    CallError::failed(e.to_string())
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ExportParams {
    /// The results folder whose recorded calls to export, relative to the session's model
    /// folder (as `experiment.results` lists them).
    pub results: String,
    /// The file to write; `RESULTS.replies.zip` next to the results folder if left out.
    #[serde(default)]
    pub out: Option<String>,
    /// Write the same files into a folder instead of a zip (for a package whose own RO-Crate
    /// describes them); `out` is then the folder, `RESULTS.replies` if left out.
    #[serde(default)]
    pub folder: bool,
    /// Put the model and its input files in the file too, so it replays on its own. Their own
    /// license travels with them (the NetLogo Models Library's models are CC BY-NC-SA).
    #[serde(default)]
    pub with_model: bool,
    /// The replies' license: an SPDX id or a URL. Left out, they are unlicensed (the default);
    /// `CC-BY-4.0` is the one to suggest to the user.
    #[serde(default)]
    pub license: Option<String>,
    /// The authors, each with an optional ORCID iD. Left out, the project's `[[authors]]` in
    /// `logos.toml`; when that is empty too, ask the user and pass them here.
    #[serde(default)]
    pub authors: Option<Vec<replies::Person>>,
    /// Also write `authors` into `logos.toml`.
    #[serde(default)]
    pub save_authors: bool,
}

pub struct ExportReplies;

impl Capability for ExportReplies {
    const NAME: &'static str = "experiment.export_replies";
    const DESCRIPTION: &'static str = "Writes the language model replies recorded in a results folder to one file with what a replay needs: the model's and input files' SHA-256, each run's seed and measurements, and every call, which holds no keys; the file is also an RO-Crate with the license and authors given.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = ExportParams;
    type Output = replies::ExportedReplies;

    fn summary(p: &ExportParams) -> String {
        format!("Export the recorded replies of {}", p.results)
    }

    fn call(cx: &Context, p: ExportParams) -> Result<replies::ExportedReplies, CallError> {
        let results = cx.resolve(&p.results)?;
        let out = match &p.out {
            Some(o) => cx.resolve(o)?,
            None => {
                let name = results
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "experiment".into());
                if p.folder {
                    results.with_file_name(format!("{name}.replies"))
                } else {
                    results.with_file_name(format!("{name}.{}", replies::EXTENSION))
                }
            }
        };
        let project = logos_experiment::results::ResultsDir::open(&results)
            .map_err(failed)?
            .meta
            .project;
        let mut authors = p.authors.clone().unwrap_or_default();
        if let Some(given) = &p.authors {
            for a in given {
                if let Some(o) = &a.orcid
                    && !logos_project::is_orcid(o)
                {
                    return Err(failed(format!("{o} isn't an ORCID iD")));
                }
            }
        }
        let toml = project.join(logos_project::PROJECT_FILE);
        if toml.is_file() {
            let mut proj = logos_project::Project::open(&project).map_err(failed)?;
            if p.authors.is_none() {
                authors = proj
                    .authors()
                    .map_err(failed)?
                    .into_iter()
                    .map(|a| replies::Person {
                        name: a.name,
                        orcid: a.orcid,
                    })
                    .collect();
            } else if p.save_authors {
                let list: Vec<logos_project::Author> = authors
                    .iter()
                    .map(|a| logos_project::Author {
                        name: a.name.clone(),
                        orcid: a.orcid.clone(),
                    })
                    .collect();
                proj.set_authors(&list).map_err(failed)?;
                proj.save().map_err(failed)?;
            }
        } else if p.save_authors {
            return Err(failed(
                "the project has no logos.toml to save the authors in".to_owned(),
            ));
        }
        replies::export(
            &results,
            &out,
            &replies::ExportOptions {
                with_model: p.with_model,
                folder: p.folder,
                license: p.license.clone(),
                authors,
                secrets: Vec::new(),
            },
        )
        .map_err(failed)
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ImportParams {
    /// The file (or folder) of replies, relative to the session's model folder.
    pub file: String,
    /// The results folder to write; `results/EXPERIMENT-imported-DATE` if left out.
    #[serde(default)]
    pub out: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportedReplies {
    /// The results folder written, relative to the model's folder: replay it with
    /// `experiment.start` and `replay`, or `logos run --replay`.
    pub folder: String,
    pub experiment: String,
    /// The tool whose language the model is in, and its version.
    pub tool: String,
    pub tool_version: String,
    /// The engine the replies were recorded on, and its version, which the replay needs.
    pub engine: String,
    pub engine_version: String,
    pub runs: u64,
}

pub struct ImportReplies;

impl Capability for ImportReplies {
    const NAME: &'static str = "experiment.import_replies";
    const DESCRIPTION: &'static str = "Checks that the model and input files are the ones a file of replies was recorded with, saying what differs if not, and writes a results folder from it that replays with no keys or network.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = ImportParams;
    type Output = ImportedReplies;

    fn summary(p: &ImportParams) -> String {
        format!("Import the recorded replies in {}", p.file)
    }

    fn call(cx: &Context, p: ImportParams) -> Result<ImportedReplies, CallError> {
        let model = cx.model(None)?;
        let project = model
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        let file = cx.resolve(&p.file)?;
        let package = replies::open(&file).map_err(failed)?;
        let m = &package.manifest;
        let out = match &p.out {
            Some(o) => cx.resolve(o)?,
            None => logos_experiment::results::unused_path(project.join("results").join(format!(
                "{}-imported-{}",
                m.experiment
                    .chars()
                    .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    })
                    .collect::<String>(),
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            ))),
        };
        let dir = package.import(&project, &out).map_err(failed)?;
        Ok(ImportedReplies {
            folder: dir
                .strip_prefix(&project)
                .unwrap_or(&dir)
                .to_string_lossy()
                .replace('\\', "/"),
            experiment: m.experiment.clone(),
            tool: m.tool.clone(),
            tool_version: m.tool_version.clone(),
            engine: m.engine.clone(),
            engine_version: m.engine_version.clone(),
            runs: m.runs.len() as u64,
        })
    }
}
