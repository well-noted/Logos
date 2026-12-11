//! Opening, making, converting, saving and closing models, recovery of autosaved copies, and a
//! model's Info text and background.

use std::path::{Path, PathBuf};

use serde_json::{Value as Json, json};

use crate::assistant;
use crate::commands::companion::companion_of;
use crate::editors;
use crate::session::{AppError, AppResult, ModelView};
#[cfg(feature = "llm-and-publishing")]
use crate::share;
#[cfg(feature = "llm-and-publishing")]
use crate::state::odd_draft;
use crate::state::{CoreState, blocking, model_path};
use crate::workspace;

#[tauri::command]
pub(crate) async fn model_open(core: CoreState<'_>, path: PathBuf) -> AppResult<ModelView> {
    let core = core.inner().clone();
    blocking(move || {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "nlogo" || ext == "nlogo3d" {
            return Err(AppError {
                message: "legacy".into(),
                span: None,
                detail: Some(suggest_converted(&path).display().to_string()),
            });
        }
        let view = core.sessions()?.open(&path)?;
        if core.autosaves.read(&path).is_some() {
            core.pending_recovery.lock().unwrap().insert(path.clone());
        }
        core.settings.lock().unwrap().add_recent(&path);
        core.save_settings();
        Ok(view)
    })
    .await
}

/// File > New model: a blank model with no file, unsaved until Save As.
#[tauri::command]
pub(crate) async fn model_new(core: CoreState<'_>) -> AppResult<ModelView> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.new_model()).await
}

/// Where a converted copy of a legacy model goes: next to it, with `.nlogox`, and a number
/// when that name is taken. The original is never changed.
fn suggest_converted(source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".into());
    let dir = source.parent().unwrap_or(Path::new("."));
    let first = dir.join(format!("{stem}.nlogox"));
    if !first.exists() {
        return first;
    }
    (2..1000)
        .map(|n| dir.join(format!("{stem} ({n}).nlogox")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

#[tauri::command]
pub(crate) async fn model_convert(
    core: CoreState<'_>,
    source: PathBuf,
    output: PathBuf,
) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || {
        let r = core.sessions()?.bridge().convert_legacy(&source, &output)?;
        Ok(serde_json::to_value(&r).unwrap_or_default())
    })
    .await
}

#[tauri::command]
pub(crate) async fn model_close(core: CoreState<'_>, id: u64) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let path = model_path(&core, id)?;
        core.sessions()?.close(id)?;
        core.frame_pacers.lock().unwrap().remove(&id);
        if let Ok(c) = companion_of(&core) {
            c.hub().forget_view(id);
        }
        // Proposed chart edits don't outlive the model; the chat that made them says so.
        assistant::drop_proposals(&core, &path, "the model was closed");
        // The user has saved or chosen not to save by now; an unanswered recovery stays.
        if !core.pending_recovery.lock().unwrap().contains(&path) {
            core.autosaves.remove(&path);
        }
        Ok(())
    })
    .await
}

/// Sets the Interface tab's background for this model (`#rrggbb`), or clears it (`None`) so
/// the Settings default applies. A comment line in the model's code, one undo step.
#[tauri::command]
pub(crate) async fn model_set_background(
    core: CoreState<'_>,
    id: u64,
    color: Option<String>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        core.sessions()?.set_background(id, color.as_deref())?;
        // A phone showing the model reads it again, to draw the new background.
        (core.emit)("model-widgets", json!({ "model": id }));
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn model_set_info(core: CoreState<'_>, id: u64, info: String) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let dirty = s.set_info(id, &info)?;
        let (can_undo, can_redo) = s.history(id)?;
        Ok(json!({ "dirty": dirty, "canUndo": can_undo, "canRedo": can_redo }))
    })
    .await
}

#[tauri::command]
pub(crate) async fn model_save(core: CoreState<'_>, id: u64) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        core.sessions()?.save(id)?;
        let path = model_path(&core, id)?;
        core.pending_recovery.lock().unwrap().remove(&path);
        core.autosaves.remove(&path);
        // The ODD kept as data follows the saved model; a failure leaves the save done.
        #[cfg(feature = "llm-and-publishing")]
        if let Err(e) = odd_draft(&core, id).and_then(|els| {
            share::odd::sync(&path, &els, false)
                .map(|_| ())
                .map_err(AppError::new)
        }) {
            eprintln!("odd: {}: {}", path.display(), e.message);
        }
        Ok(())
    })
    .await
}

/// Save As: the model, with its unsaved edits, goes to `path`, which becomes the open model
/// (a new id); the old file is left as it was.
#[tauri::command]
pub(crate) async fn model_save_as(
    core: CoreState<'_>,
    id: u64,
    path: PathBuf,
) -> AppResult<ModelView> {
    let core = core.inner().clone();
    blocking(move || {
        let old = model_path(&core, id)?;
        let mut view = core.sessions()?.save_as(id, &path)?;
        // The edits are saved in the new file, so neither file has a recovery to offer.
        for p in [&old, &view.path] {
            core.pending_recovery.lock().unwrap().remove(p);
            core.autosaves.remove(p);
        }
        if view.id != id {
            // The flowchart goes with the model. Not copying it, like the Info files below, is
            // a problem of the new model rather than a failed save, so the app still opens it.
            if let Err(e) = editors::flow::follow_save_as(&old, &view.path) {
                view.errors.push(AppError {
                    detail: Some("save as".into()),
                    ..e
                });
            }
            // So does its ODD.
            #[cfg(feature = "llm-and-publishing")]
            if let Err(e) = share::odd::follow_save_as(&old, &view.path) {
                view.errors.push(AppError {
                    detail: Some("save as".into()),
                    ..AppError::new(e)
                });
            }
            assistant::drop_proposals(&core, &old, "the model was saved under a new name");
            core.settings.lock().unwrap().add_recent(&view.path);
            core.save_settings();
            // So do the files its Info tab names beside it.
            let info = core
                .sessions()?
                .get(view.id)?
                .nlogox()
                .info()
                .unwrap_or_default();
            for name in editors::infomedia::follow_save_as(&old, &view.path, &info) {
                view.errors.push(AppError {
                    detail: Some("save as".into()),
                    ..AppError::new(format!(
                        "A file the Info tab names wasn't copied beside the model: {name}"
                    ))
                });
            }
            // And the model's data folder, `logos.toml` and notices (an added file travels with its model).
            for problem in workspace::savecopy::follow_save_as(&old, &view.path) {
                view.errors.push(AppError {
                    detail: Some("save as".into()),
                    ..AppError::new(problem)
                });
            }
        }
        Ok(view)
    })
    .await
}

/// Reopens the model on NetLogo after a run on the native engine stopped where NetLogo would
/// not: a new id, as after Save As, with unsaved edits kept.
#[tauri::command]
pub(crate) async fn model_reopen_netlogo(core: CoreState<'_>, id: u64) -> AppResult<ModelView> {
    let core = core.inner().clone();
    blocking(move || {
        let view = core.sessions()?.reopen_on_netlogo(id)?;
        if view.id != id
            && let Ok(c) = companion_of(&core)
        {
            c.hub().forget_view(id);
        }
        Ok(view)
    })
    .await
}

/// The autosaved copy of a model the app stopped without saving, with a diff against the
/// file on disk.
#[tauri::command]
pub(crate) async fn model_recovery(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Option<workspace::recovery::Recovery>> {
    let core = core.inner().clone();
    blocking(move || {
        let path = model_path(&core, id)?;
        let disk = std::fs::read_to_string(&path).unwrap_or_default();
        let r = core.autosaves.recovery(&path, &disk);
        if r.is_none() {
            core.pending_recovery.lock().unwrap().remove(&path);
        }
        Ok(r)
    })
    .await
}

/// Restores the autosaved copy (`restore` true) or throws it away.
#[tauri::command]
pub(crate) async fn model_resolve_recovery(
    core: CoreState<'_>,
    id: u64,
    restore: bool,
) -> AppResult<Option<ModelView>> {
    let core = core.inner().clone();
    blocking(move || {
        let path = model_path(&core, id)?;
        let view = if restore {
            let (text, _) = core
                .autosaves
                .read(&path)
                .ok_or_else(|| AppError::new("The autosaved copy is gone."))?;
            Some(core.sessions()?.restore(id, text)?)
        } else {
            core.autosaves.remove(&path);
            None
        };
        core.pending_recovery.lock().unwrap().remove(&path);
        Ok(view)
    })
    .await
}

/// Takes the file on disk, dropping unsaved edits, and applies it (after another program
/// changed it, or File > Revert to saved).
#[tauri::command]
pub(crate) async fn model_reload(core: CoreState<'_>, id: u64) -> AppResult<ModelView> {
    let core = core.inner().clone();
    blocking(move || {
        let view = core.sessions()?.reload(id)?;
        if let Some(proxy) = core.lsp.lock().unwrap().clone() {
            let text = std::fs::read_to_string(&view.path).unwrap_or_default();
            proxy.refresh(&view.path, &text);
        }
        Ok(view)
    })
    .await
}
