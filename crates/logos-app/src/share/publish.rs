//! The Publish dialog's host side: the description, the
//! packages, and the Zenodo draft with the person's token from the credential store. Only in a
//! build with the `llm-and-publishing` feature. Nothing here publishes: CoMSES's page and the
//! Zenodo draft are opened for the person to finish.

use std::path::{Path, PathBuf};

use logos_publish::{Built, Description, Form, Missing, Options};
use serde::Serialize;

use crate::session::{AppError, AppResult};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Described {
    pub description: Description,
    pub missing: Missing,
}

pub fn describe(model: &Path) -> AppResult<Described> {
    let dir = model.parent().unwrap_or(Path::new("."));
    let project = logos_project::Project::open_for_publishing(dir)
        .map_err(|e| AppError::new(e.to_string()))?;
    let (description, missing) = Description::read(&project, None).map_err(AppError::new)?;
    Ok(Described {
        description,
        missing,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Packaged {
    #[serde(flatten)]
    pub built: Built,
    pub repository: Option<logos_publish::github::Repository>,
}

/// The values of the project's secrets, removed from recorded replies wherever they appear.
fn project_secrets(dir: &Path, passphrase: Option<&str>) -> Vec<(String, String)> {
    let Ok(project) = logos_project::Project::open(dir) else {
        return Vec::new();
    };
    let declared = project.secrets().unwrap_or_default();
    let names: Vec<String> = declared
        .required
        .into_iter()
        .chain(declared.optional)
        .collect();
    let Ok(store) = crate::workspace::project::open_store(passphrase) else {
        return Vec::new();
    };
    logos_secrets::resolve(store.as_ref(), project.id().as_deref(), &names)
        .unwrap_or_default()
        .into_iter()
        .map(|(k, (v, _))| (k, v.reveal().to_owned()))
        .collect()
}

/// Writes the packages into `publish/` beside the model, and with `github` a git repository
/// beside them (`publish/NAME-repository`).
pub fn package(
    model: &Path,
    form: Form,
    results: Vec<PathBuf>,
    runs: Vec<String>,
    github: bool,
    passphrase: Option<&str>,
) -> AppResult<Packaged> {
    let dir = model.parent().unwrap_or(Path::new(".")).to_owned();
    if github && form == Form::RoCrate {
        return Err(AppError::new(
            "The GitHub route holds the package in CoMSES's layout: choose CoMSES's layout or both.",
        ));
    }
    let built = logos_publish::build(
        &dir,
        &Options {
            form,
            results,
            out: dir.join("publish"),
            date: None,
            secrets: project_secrets(&dir, passphrase),
            runs,
        },
    )
    .map_err(AppError::new)?;
    let repository = match github {
        false => None,
        true => {
            let g = dir
                .join("publish")
                .join(format!("{}-repository", built.description.slug()));
            let comses = built
                .packages
                .iter()
                .find(|p| p.layout == logos_publish::Layout::Comses)
                .ok_or_else(|| AppError::new("No package in CoMSES's layout was written."))?;
            Some(
                logos_publish::github::prepare(comses, &built.description, &g, None)
                    .map_err(AppError::new)?,
            )
        }
    };
    Ok(Packaged { built, repository })
}

/// Makes a draft on Zenodo (or its sandbox) holding `package`, with the token stored as
/// `ZENODO_TOKEN` (`ZENODO_SANDBOX_TOKEN`). Leaves it a draft.
pub fn zenodo(
    package: &Path,
    sandbox: bool,
    passphrase: Option<&str>,
) -> AppResult<logos_publish::zenodo::Draft> {
    use logos_publish::zenodo;
    let p = logos_publish::package::open(package).map_err(AppError::new)?;
    let file = package.join(logos_publish::meta::ZENODO_FILE);
    let metadata: serde_json::Value = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| AppError::new(format!("{} can't be read.", file.display())))?;
    let (base, name) = if sandbox {
        (zenodo::SANDBOX, zenodo::SANDBOX_TOKEN_SECRET)
    } else {
        (zenodo::ZENODO, zenodo::TOKEN_SECRET)
    };
    let store = crate::workspace::project::open_store(passphrase)
        .map_err(|e| AppError::new(e.to_string()))?;
    let token = logos_secrets::resolve(store.as_ref(), None, &[name.to_owned()])
        .map_err(|e| AppError::new(e.to_string()))?
        .remove(name)
        .ok_or_else(|| {
            AppError::new(format!(
                "No Zenodo token is stored. Make a personal token with the deposit:write scope \
                 on {base} (Account, Applications) and store it as {name} for all your \
                 projects in Settings, Secrets."
            ))
        })?
        .0;
    zenodo::draft(base, token.reveal(), &p, &metadata, &zenodo::zip_path(&p)).map_err(AppError::new)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubDefaults {
    /// The signed-in `gh` account, when there is one.
    pub owner: Option<String>,
    /// A repository name from the model's name.
    pub repo: String,
    /// Why `owner` is empty: `gh` missing or not signed in.
    pub problem: Option<String>,
}

/// The GitHub section's defaults: the owner from the person's own `gh` login and a repository
/// name from the model's name. Logos never sees a token.
pub fn github_defaults(model: &Path) -> AppResult<GithubDefaults> {
    let described = describe(model)?;
    let repo = logos_publish::push::slugify(&described.description.title);
    let dir = model.parent().unwrap_or(Path::new("."));
    Ok(
        match logos_publish::push::default_owner(&logos_publish::push::System, dir) {
            Ok(owner) => GithubDefaults {
                owner: Some(owner),
                repo,
                problem: None,
            },
            Err(e) => GithubDefaults {
                owner: None,
                repo,
                problem: Some(e),
            },
        },
    )
}

/// Creates the private repository on GitHub and pushes the prepared repository (and with
/// `release` a release of its tag) to it. The dialog has asked the person first.
pub fn github_push(
    model: &Path,
    package: &Path,
    repository: &Path,
    tag: &str,
    owner: &str,
    repo: &str,
    release: bool,
) -> AppResult<logos_publish::push::Pushed> {
    let plan = logos_publish::push::PushPlan::new(owner, repo, release).map_err(AppError::new)?;
    let package = logos_publish::package::open(package).map_err(AppError::new)?;
    let described = describe(model)?;
    let repository = logos_publish::github::Repository {
        dir: repository.to_owned(),
        tag: tag.to_owned(),
        commit: String::new(),
        next: Vec::new(),
    };
    logos_publish::push::push(
        &logos_publish::push::System,
        &repository,
        &package,
        &described.description,
        &plan,
    )
    .map_err(AppError::new)
}
