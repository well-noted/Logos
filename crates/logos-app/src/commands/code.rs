//! The Code tab and the Interface editor: setting and checking code, the outline, inferred
//! widgets for unbound names, editing widgets, undo, comparing code, splitting code into `.nls`
//! files, and the language server's connection.

use std::path::{Path, PathBuf};

use logos_capabilities::OutlineEntry;
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::editors;
use crate::editors::widgets::{WidgetOp, apply_widget_op};
use crate::lsp;
use crate::session::{self, AppError, AppResult, ModelView};
use crate::settings;
use crate::state::{CoreState, blocking, model_path};
use crate::workspace;

#[tauri::command]
pub(crate) async fn model_set_code(core: CoreState<'_>, id: u64, code: String) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let dirty = s.set_code(id, &code)?;
        let changed = s.get(id)?.code_changed_since_apply();
        let (can_undo, can_redo) = s.history(id)?;
        Ok(json!({ "dirty": dirty, "notApplied": changed, "canUndo": can_undo, "canRedo": can_redo }))
    })
    .await
}

/// What applying the edited code would remove from the world; changes nothing.
#[tauri::command]
pub(crate) async fn model_apply_check(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<logos_protocol::RecompileResult> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.apply_check(id)).await
}

/// Compiles commands written in a plot or pen field against the model's code; the answer says
/// where the first compile error is, for the plot editor.
#[tauri::command]
pub(crate) async fn model_check_snippet(
    core: CoreState<'_>,
    id: u64,
    source: String,
) -> AppResult<editors::snippet::SnippetCheck> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.check_snippet(id, &source)).await
}

#[tauri::command]
pub(crate) async fn model_apply(core: CoreState<'_>, id: u64) -> AppResult<ModelView> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.apply(id)).await
}

#[tauri::command]
pub(crate) async fn model_outline(core: CoreState<'_>, id: u64) -> AppResult<Vec<OutlineEntry>> {
    let core = core.inner().clone();
    blocking(move || {
        let sessions = core.sessions()?;
        sessions.outline(id, &|extensions| core.language_table(extensions))
    })
    .await
}

#[tauri::command]
pub(crate) async fn model_infer_unbound(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<logos_lsp::unbound::UnboundReport> {
    let core = core.inner().clone();
    blocking(move || {
        let sessions = core.sessions()?;
        sessions.infer_unbound(id, &|extensions| core.language_table(extensions))
    })
    .await
}

#[tauri::command]
pub(crate) fn lsp_send(core: CoreState, message: String) -> AppResult<()> {
    let proxy = core.lsp.lock().unwrap().clone();
    let Some(proxy) = proxy else {
        return Err(AppError::new("the language server isn't running"));
    };
    let sessions = core.sessions.lock().unwrap().clone();
    proxy.editor_message(&message, |path| sessions.as_ref()?.text_of(path));
    Ok(())
}

#[tauri::command]
pub(crate) fn lsp_code_uri(core: CoreState, id: u64) -> AppResult<String> {
    let s = core.sessions()?.get(id)?;
    lsp::LspProxy::code_uri(&s.path).ok_or_else(|| AppError::new("the model's path can't be a URI"))
}

#[tauri::command]
pub(crate) async fn model_widgets(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Vec<logos_nlogox::Widget>> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let widgets = s.widgets_of(id)?;
        if let (Some(proxy), Some(m)) = (core.lsp.lock().unwrap().clone(), s.get(id).ok())
            && let Some(text) = s.text_of(&m.path)
        {
            proxy.refresh(&m.path, &text);
        }
        Ok(widgets)
    })
    .await
}

/// One interface edit, or several as one undo step (`batch`, used by replace).
#[tauri::command]
pub(crate) async fn model_edit_widget(
    core: CoreState<'_>,
    id: u64,
    op: WidgetOp,
) -> AppResult<session::WidgetEdit> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let res = s.edit_widgets(id, |n| apply_widget_op(n, op))?;
        if let (Some(proxy), Ok(m)) = (core.lsp.lock().unwrap().clone(), s.get(id))
            && let Some(text) = s.text_of(&m.path)
        {
            proxy.refresh(&m.path, &text);
        }
        Ok(res)
    })
    .await
}

/// The code of a model file, for comparing: `.nlogox`, or the code section of a legacy
/// `.nlogo` file.
fn code_of_file_text(path: &Path, text: &str) -> AppResult<String> {
    let legacy = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("nlogo") || e.eq_ignore_ascii_case("nlogo3d"));
    if legacy {
        return Ok(text
            .split("@#$#@#$#@")
            .next()
            .unwrap_or_default()
            .to_string());
    }
    let n = logos_nlogox::Nlogox::parse(text.to_string())
        .map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
    n.code().map_err(|e| AppError::new(e.to_string()))
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum CompareSource {
    /// The model file as saved on disk.
    Saved,
    /// The model file as committed at git HEAD.
    Head,
    /// Another model file.
    File { path: PathBuf },
}

#[derive(Serialize)]
pub(crate) struct CompareText {
    label: String,
    code: String,
}

/// Code to compare the open model's code with (the Code tab's Compare).
#[tauri::command]
pub(crate) async fn model_compare_source(
    core: CoreState<'_>,
    id: u64,
    source: CompareSource,
) -> AppResult<CompareText> {
    let core = core.inner().clone();
    blocking(move || {
        let path = model_path(&core, id)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match source {
            CompareSource::Saved => {
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
                Ok(CompareText {
                    label: format!("{name} (saved)"),
                    code: code_of_file_text(&path, &text)?,
                })
            }
            CompareSource::Head => {
                let dir = path.parent().unwrap_or(Path::new("."));
                let text = workspace::git::file_at_head(dir, &name).ok_or_else(|| {
                    AppError::new("The model isn't committed in a git repository.")
                })?;
                Ok(CompareText {
                    label: format!("{name} (git HEAD)"),
                    code: code_of_file_text(&path, &text)?,
                })
            }
            CompareSource::File { path: other } => {
                let text = std::fs::read_to_string(&other)
                    .map_err(|e| AppError::new(format!("{}: {e}", other.display())))?;
                Ok(CompareText {
                    label: other
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    code: code_of_file_text(&other, &text)?,
                })
            }
        }
    })
    .await
}

#[tauri::command]
pub(crate) async fn model_undo(
    core: CoreState<'_>,
    id: u64,
    redo: bool,
) -> AppResult<session::WidgetEdit> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let res = s.undo_redo(id, redo)?;
        if let (Some(proxy), Ok(m)) = (core.lsp.lock().unwrap().clone(), s.get(id))
            && let Some(text) = s.text_of(&m.path)
        {
            proxy.refresh(&m.path, &text);
        }
        Ok(res)
    })
    .await
}

#[tauri::command]
pub(crate) fn code_split_propose(code: String) -> editors::codesplit::Proposal {
    editors::codesplit::propose(&code)
}

/// The `[code.split]` setting: [mode, folder], or null.
#[tauri::command]
pub(crate) async fn code_split_mode(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Option<(String, String)>> {
    let core = core.inner().clone();
    blocking(move || editors::codesplit::mode(&*core.sessions()?, id)).await
}

#[tauri::command]
pub(crate) async fn code_split_apply(core: CoreState<'_>, id: u64) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || editors::codesplit::apply_proposal(&*core.sessions()?, id)).await
}

#[tauri::command]
pub(crate) async fn code_split_move(
    core: CoreState<'_>,
    id: u64,
    procedure: String,
    section: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        editors::codesplit::move_procedure(&*core.sessions()?, id, &procedure, &section)
    })
    .await
}

#[tauri::command]
pub(crate) async fn code_split_remove(core: CoreState<'_>, id: u64) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || editors::codesplit::unsplit(&*core.sessions()?, id)).await
}

#[tauri::command]
pub(crate) async fn code_split_to_files(
    core: CoreState<'_>,
    id: u64,
    folder: String,
) -> AppResult<Vec<String>> {
    let core = core.inner().clone();
    blocking(move || {
        let names = editors::codesplit::to_files(&*core.sessions()?, id, &folder)?;
        let path = model_path(&core, id)?;
        core.pending_recovery.lock().unwrap().remove(&path);
        core.autosaves.remove(&path);
        Ok(names)
    })
    .await
}

#[tauri::command]
pub(crate) async fn code_split_from_files(
    core: CoreState<'_>,
    id: u64,
    files: Vec<String>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        editors::codesplit::from_files(&*core.sessions()?, id, &files)?;
        let path = model_path(&core, id)?;
        core.pending_recovery.lock().unwrap().remove(&path);
        core.autosaves.remove(&path);
        Ok(())
    })
    .await
}

/// An `.nls` file next to the model, by its path relative to the model's folder.
#[tauri::command]
pub(crate) async fn nls_read(core: CoreState<'_>, id: u64, path: String) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || {
        let full = editors::codesplit::nls_path(&model_path(&core, id)?, &path)?;
        std::fs::read_to_string(&full).map_err(|e| AppError::new(format!("Can't read {path}: {e}")))
    })
    .await
}

#[tauri::command]
pub(crate) async fn nls_write(
    core: CoreState<'_>,
    id: u64,
    path: String,
    text: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let full = editors::codesplit::nls_path(&model_path(&core, id)?, &path)?;
        settings::write_atomically(&full, text.as_bytes()).map_err(|e| AppError::new(e.to_string()))
    })
    .await
}
