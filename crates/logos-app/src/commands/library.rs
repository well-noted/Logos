//! The Models Library browser: NetLogo's own library and Logos's examples, and copying a model
//! out of them.

use std::path::PathBuf;

use tauri::Manager;

use crate::netlogo;
use crate::session::{AppError, AppResult};
use crate::state::{Core, CoreState, blocking};
use crate::workspace;

/// NetLogo's Models Library in `dir` (the install's `models` folder), indexed once for the
/// install's version .
#[tauri::command]
pub(crate) async fn library_index(
    core: CoreState<'_>,
    dir: PathBuf,
) -> AppResult<workspace::library::LibraryIndex> {
    let cache = core.store.dir().to_path_buf();
    blocking(move || {
        let version = dir
            .parent()
            .and_then(netlogo::engine::install_version)
            .unwrap_or_else(|| "unknown".into());
        workspace::library::index(&dir, &version, &cache)
    })
    .await
}

/// A Models Library model's picture and description.
#[tauri::command]
pub(crate) async fn library_entry(
    dir: PathBuf,
    path: String,
) -> AppResult<workspace::library::LibraryEntry> {
    blocking(move || workspace::library::entry(&dir, &path)).await
}

/// Where the user's copies of Logos's own models go: `Logos models` in their Documents (or,
/// without one, the app's data folder). A run with `LOGOS_APP_DATA_DIR` keeps them in that
/// folder too, apart from the user's Documents.
fn logos_copies_dir(app: &tauri::AppHandle, core: &Core) -> PathBuf {
    let own = core.store.dir().join("Logos models");
    if std::env::var_os("LOGOS_APP_DATA_DIR").is_some() {
        return own;
    }
    app.path()
        .document_dir()
        .map(|d| d.join("Logos models"))
        .unwrap_or(own)
}

/// Logos's own models (the showcase models it ships), listed by `library.toml` in their
/// folder. None when this build has no such folder.
#[tauri::command]
pub(crate) async fn logos_library_index() -> AppResult<Option<workspace::library::LogosLibrary>> {
    blocking(|| {
        workspace::library::logos_models_dir()
            .map(|d| workspace::library::logos_index(&d))
            .transpose()
    })
    .await
}

/// One of Logos's own models: its picture and description, and the user's copy of it.
#[tauri::command]
pub(crate) async fn logos_library_entry(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    file: String,
) -> AppResult<workspace::library::LogosEntry> {
    let copies = logos_copies_dir(&app, &core);
    blocking(move || {
        let dir = workspace::library::logos_models_dir()
            .ok_or_else(|| AppError::new("This build of Logos has no models of its own."))?;
        workspace::library::logos_entry(&dir, &file, Some(&copies))
    })
    .await
}

/// A picture a description of one of Logos's own models names, as the Info tab gets it.
#[tauri::command]
pub(crate) async fn logos_library_media(
    file: String,
    src: String,
) -> AppResult<crate::editors::infomedia::Shown> {
    blocking(move || {
        let dir = workspace::library::logos_models_dir()
            .ok_or_else(|| AppError::new("This build of Logos has no models of its own."))?;
        workspace::library::logos_media(&dir, &file, &src)
    })
    .await
}

/// The user's copy of one of Logos's own models, made now if they have none or `fresh`: the
/// model to open, so the shipped model is never edited in place.
#[tauri::command]
pub(crate) async fn logos_library_copy(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    file: String,
    fresh: bool,
) -> AppResult<PathBuf> {
    let copies = logos_copies_dir(&app, &core);
    blocking(move || {
        let dir = workspace::library::logos_models_dir()
            .ok_or_else(|| AppError::new("This build of Logos has no models of its own."))?;
        workspace::library::logos_copy(&dir, &file, &copies, fresh)
    })
    .await
}
