//! The Publish dialog, only in a build with the `llm-and-publishing` feature.

use std::path::PathBuf;

use crate::session::AppResult;
use crate::share;
use crate::state::{CoreState, blocking, model_path};

/// The description a publishing package's metadata files are written from.
#[cfg(feature = "llm-and-publishing")]
#[tauri::command]
pub(crate) async fn publish_describe(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<share::publish::Described> {
    let core = core.inner().clone();
    blocking(move || share::publish::describe(&model_path(&core, id)?)).await
}

/// Packages the model with its evidence beside it, in `publish/`.
#[cfg(feature = "llm-and-publishing")]
#[tauri::command]
pub(crate) async fn publish_package(
    core: CoreState<'_>,
    id: u64,
    form: logos_publish::Form,
    results: Vec<PathBuf>,
    runs: Option<Vec<String>>,
    github: bool,
) -> AppResult<share::publish::Packaged> {
    let core = core.inner().clone();
    blocking(move || {
        let pass = core.passphrase.lock().unwrap().clone();
        share::publish::package(
            &model_path(&core, id)?,
            form,
            results,
            runs.unwrap_or_default(),
            github,
            pass.as_deref(),
        )
    })
    .await
}

/// The GitHub section's defaults: the owner from the person's own `gh` login, the repository
/// name from the model's name.
#[cfg(feature = "llm-and-publishing")]
#[tauri::command]
pub(crate) async fn publish_github_defaults(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<share::publish::GithubDefaults> {
    let core = core.inner().clone();
    blocking(move || share::publish::github_defaults(&model_path(&core, id)?)).await
}

/// Creates a PRIVATE GitHub repository with the person's own `gh` login and pushes the
/// prepared repository to it, after the dialog's confirmation.
#[cfg(feature = "llm-and-publishing")]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn publish_github_push(
    core: CoreState<'_>,
    id: u64,
    package: PathBuf,
    repository: PathBuf,
    tag: String,
    owner: String,
    repo: String,
    release: bool,
) -> AppResult<logos_publish::push::Pushed> {
    let core = core.inner().clone();
    blocking(move || {
        share::publish::github_push(
            &model_path(&core, id)?,
            &package,
            &repository,
            &tag,
            &owner,
            &repo,
            release,
        )
    })
    .await
}

/// Makes a Zenodo draft of a package, never published.
#[cfg(feature = "llm-and-publishing")]
#[tauri::command]
pub(crate) async fn publish_zenodo(
    core: CoreState<'_>,
    package: PathBuf,
    sandbox: bool,
) -> AppResult<logos_publish::zenodo::Draft> {
    let core = core.inner().clone();
    blocking(move || {
        let pass = core.passphrase.lock().unwrap().clone();
        share::publish::zenodo(&package, sandbox, pass.as_deref())
    })
    .await
}
