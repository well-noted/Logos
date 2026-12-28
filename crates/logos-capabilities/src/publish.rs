//! Publishing a model with its evidence: `publish.describe`
//! and `publish.package`, as `logos publish describe` and `logos publish` do them. Only in a
//! build with the `llm-and-publishing` feature.
//!
//! The Zenodo draft is not a capability: it sends the person's own token, which the app and
//! `logos publish zenodo` take from the credential store on the person's request, and which a
//! session never sees. Nothing here uploads or publishes.

use std::path::PathBuf;

use logos_publish::{Built, Description, Form, Missing, Options};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::read::NoParams;
use crate::{CallError, Capability, Category, Context};

fn failed(e: impl std::fmt::Display) -> CallError {
    CallError::failed(e.to_string())
}

/// The project folder of the session's model.
fn project_dir(cx: &Context) -> Result<PathBuf, CallError> {
    let model = cx.model(None)?;
    Ok(model.parent().map(PathBuf::from).unwrap_or_default())
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Described {
    pub description: Description,
    pub missing: Missing,
}

/// The description every metadata file of a package is written from.
pub struct Describe;

impl Capability for Describe {
    const NAME: &'static str = "publish.describe";
    const DESCRIPTION: &'static str = "The description of the model that a publishing package's metadata files (codemeta.json, CITATION.cff, .zenodo.json, the RO-Crate) are written from: [publication] and [[authors]] in logos.toml with the model's tool and extensions, and which fields are still missing.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = NoParams;
    type Output = Described;

    fn call(cx: &Context, _: NoParams) -> Result<Described, CallError> {
        let project =
            logos_project::Project::open_for_publishing(project_dir(cx)?).map_err(failed)?;
        let (description, missing) = Description::read(&project, None).map_err(failed)?;
        Ok(Described {
            description,
            missing,
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PackageParams {
    /// `comses` (CoMSES's layout, form A, with a checklist for uploading it), `ro-crate` (form
    /// B) or `both`. The user chooses.
    #[serde(default)]
    pub form: Form,
    /// Results folders to include, relative to the model's folder.
    #[serde(default)]
    pub results: Vec<String>,
    /// Experiments whose newest results to include.
    #[serde(default)]
    pub experiments: Vec<String>,
    /// Where the packages go; `publish` in the model's folder if left out.
    #[serde(default)]
    pub out: Option<String>,
    /// Also make a git repository in this folder holding the package in CoMSES's layout,
    /// committed and tagged for CoMSES's GitHub import. No remote is added; nothing is pushed.
    #[serde(default)]
    pub github: Option<String>,
    /// With `github`: also create this PRIVATE repository on GitHub (`OWNER/NAME`) with the
    /// user's own `gh` login and push the branch and the tag to it. Needs `confirmPush`.
    /// Nothing is ever made public from here.
    #[serde(default)]
    pub push: Option<String>,
    /// With `push`: also make a GitHub release of the tag with the package zip attached.
    #[serde(default)]
    pub release: bool,
    /// The user's explicit yes to the push. Without it nothing leaves the machine and the
    /// call fails with what would be pushed.
    #[serde(default)]
    pub confirm_push: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Packaged {
    #[serde(flatten)]
    pub built: Built,
    /// The git repository, when asked for.
    pub repository: Option<logos_publish::github::Repository>,
    /// The GitHub repository, when it was pushed.
    pub pushed: Option<logos_publish::push::Pushed>,
}

/// Writes the packages.
pub struct MakePackage;

impl Capability for MakePackage {
    const NAME: &'static str = "publish.package";
    const DESCRIPTION: &'static str = "Packages the model with its evidence for publishing: its files, inputs, ODD and Info tab, the chosen results with their recorded replies, an RO-Crate of the runs (Process Run Crate) and every file's SHA-256, with codemeta.json, CITATION.cff, .zenodo.json and LICENSE from one description; in CoMSES's layout, as an RO-Crate, or both. Uploads nothing unless the user confirms a push of the git repository to a new private GitHub repository with their own gh login; publishing is the user's own step.";
    const CATEGORIES: &'static [Category] = &[Category::Edit, Category::Network];
    type Params = PackageParams;
    type Output = Packaged;

    fn summary(p: &PackageParams) -> String {
        format!("Package the model for publishing ({:?})", p.form)
    }

    fn call(cx: &Context, p: PackageParams) -> Result<Packaged, CallError> {
        let dir = project_dir(cx)?;
        let mut results = Vec::new();
        for r in &p.results {
            results.push(cx.resolve(r)?);
        }
        for e in &p.experiments {
            results.push(
                logos_experiment::results::newest(&dir, e).ok_or_else(|| {
                    CallError::not_found(format!("experiment {e} has no results"))
                })?,
            );
        }
        if p.github.is_some() && p.form == Form::RoCrate {
            return Err(failed(
                "the GitHub route holds the package in CoMSES's layout: choose comses or both",
            ));
        }
        let plan = match (&p.push, &p.github) {
            (None, _) if p.release => return Err(failed("release needs push")),
            (None, _) => None,
            (Some(_), None) => {
                return Err(failed("push needs github (the folder for the repository)"));
            }
            (Some(full), Some(_)) => {
                Some(logos_publish::push::PushPlan::parse(full, p.release).map_err(failed)?)
            }
        };
        let out = match &p.out {
            Some(o) => cx.resolve(o)?,
            None => dir.join("publish"),
        };
        let github = p.github.as_deref().map(|g| cx.resolve(g)).transpose()?;
        let built = logos_publish::build(
            &dir,
            &Options {
                form: p.form,
                results,
                out,
                date: None,
                secrets: Vec::new(),
                runs: Vec::new(),
            },
        )
        .map_err(failed)?;
        let mut pushed = None;
        let repository = match github {
            None => None,
            Some(g) => {
                let comses = built
                    .packages
                    .iter()
                    .find(|p| p.layout == logos_publish::Layout::Comses)
                    .ok_or_else(|| failed("no package in CoMSES's layout was written"))?;
                let repo = logos_publish::github::prepare(comses, &built.description, &g, None)
                    .map_err(failed)?;
                if let Some(plan) = &plan {
                    if !p.confirm_push {
                        return Err(failed(format!(
                            "not pushed: {} Ask the user, then call again with confirmPush true. The repository is made locally in {}.",
                            plan.confirmation(&repo.tag, &repo.dir),
                            repo.dir.display()
                        )));
                    }
                    pushed = Some(
                        logos_publish::push::push(
                            &logos_publish::push::System,
                            &repo,
                            comses,
                            &built.description,
                            plan,
                        )
                        .map_err(failed)?,
                    );
                }
                Some(repo)
            }
        };
        Ok(Packaged {
            built,
            repository,
            pushed,
        })
    }
}
