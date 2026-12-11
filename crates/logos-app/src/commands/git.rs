//! The Git panel: status, diffs, staging, commits, branches and remotes, through the user's own
//! `git` program.

use std::path::Path;

use crate::session::AppResult;
use crate::state::{CoreState, blocking, model_path};
use crate::workspace;

#[tauri::command]
pub(crate) async fn git_status(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Option<workspace::git::GitStatus>> {
    let path = model_path(&core, id)?;
    blocking(move || Ok(path.parent().and_then(workspace::git::status))).await
}

#[tauri::command]
pub(crate) async fn git_view(core: CoreState<'_>, id: u64) -> AppResult<workspace::git::GitView> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        workspace::git::view(dir)
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_diff(
    core: CoreState<'_>,
    id: u64,
    path: String,
    staged: bool,
) -> AppResult<workspace::git::GitDiff> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        workspace::git::diff(dir, &path, staged)
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_stage_all(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<workspace::git::GitView> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        workspace::git::stage_all(m.parent().unwrap_or(Path::new(".")))
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_unstage_all(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<workspace::git::GitView> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        workspace::git::unstage_all(m.parent().unwrap_or(Path::new(".")))
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_discard(
    core: CoreState<'_>,
    id: u64,
    path: String,
) -> AppResult<workspace::git::GitView> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        workspace::git::discard(m.parent().unwrap_or(Path::new(".")), &path)
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_commit_files(
    core: CoreState<'_>,
    id: u64,
    commit: String,
) -> AppResult<Vec<workspace::git::CommitFile>> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        workspace::git::commit_files(m.parent().unwrap_or(Path::new(".")), &commit)
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_stage(
    core: CoreState<'_>,
    id: u64,
    path: String,
) -> AppResult<workspace::git::GitView> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        workspace::git::stage(dir, &path)
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_unstage(
    core: CoreState<'_>,
    id: u64,
    path: String,
) -> AppResult<workspace::git::GitView> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        workspace::git::unstage(dir, &path)
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_commit(
    core: CoreState<'_>,
    id: u64,
    message: String,
    stage_all: bool,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        workspace::git::commit(dir, &message, stage_all)
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_switch_branch(
    core: CoreState<'_>,
    id: u64,
    branch: String,
    create: bool,
) -> AppResult<workspace::git::GitView> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        workspace::git::switch_branch(dir, &branch, create)
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_file_log(
    core: CoreState<'_>,
    id: u64,
    path: Option<String>,
) -> AppResult<Vec<workspace::git::GitCommitEntry>> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        workspace::git::file_log(dir, path.as_deref(), 50)
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_commit_diff(
    core: CoreState<'_>,
    id: u64,
    commit: String,
    path: String,
) -> AppResult<workspace::git::GitDiff> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        workspace::git::commit_diff(dir, &commit, &path)
    })
    .await
}

#[tauri::command]
pub(crate) async fn git_remote_op(
    core: CoreState<'_>,
    id: u64,
    op: String,
    remote: Option<String>,
    branch: Option<String>,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        workspace::git::remote_op(dir, &op, remote.as_deref(), branch.as_deref())
    })
    .await
}
