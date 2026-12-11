//! The model's project: its status, making one, editing `logos.toml` and roles, and checking it.

use crate::session::AppResult;
use crate::state::{CoreState, blocking, model_path};
use crate::workspace;

#[tauri::command]
pub(crate) async fn project_status(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<workspace::project::ProjectView> {
    let core = core.inner().clone();
    blocking(move || workspace::project::status(&model_path(&core, id)?)).await
}

#[tauri::command]
pub(crate) async fn project_detect(
    core: CoreState<'_>,
    id: u64,
    code: String,
) -> AppResult<workspace::project::DetectionView> {
    let core = core.inner().clone();
    blocking(move || workspace::project::detect_for(&model_path(&core, id)?, &code)).await
}

#[tauri::command]
pub(crate) async fn project_init(
    core: CoreState<'_>,
    id: u64,
    choice: workspace::project::InitChoice,
) -> AppResult<workspace::project::ProjectView> {
    let core = core.inner().clone();
    blocking(move || workspace::project::init(&model_path(&core, id)?, &choice)).await
}

/// Edits `logos.toml` from the Project document.
#[tauri::command]
pub(crate) async fn project_edit(
    core: CoreState<'_>,
    id: u64,
    edit: workspace::project::ProjectEdit,
) -> AppResult<workspace::project::ProjectView> {
    let core = core.inner().clone();
    blocking(move || workspace::project::edit(&model_path(&core, id)?, edit)).await
}

#[tauri::command]
pub(crate) async fn project_set_role(
    core: CoreState<'_>,
    id: u64,
    path: String,
    role: String,
) -> AppResult<workspace::project::ProjectView> {
    let core = core.inner().clone();
    blocking(move || workspace::project::set_file_role(&model_path(&core, id)?, &path, &role)).await
}

#[tauri::command]
pub(crate) async fn project_check(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Vec<workspace::project::FindingView>> {
    let core = core.inner().clone();
    blocking(move || {
        let pass = core.passphrase.lock().unwrap().clone();
        workspace::project::check_project(&model_path(&core, id)?, pass.as_deref())
    })
    .await
}
