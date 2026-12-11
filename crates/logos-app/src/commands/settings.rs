//! Settings, themes, secrets and the local API's clients: reading and writing the settings,
//! custom themes, the credential store, provider keys, and approvals of agents' requests.

use std::path::PathBuf;

use serde_json::{Value as Json, json};

use crate::api;
use crate::session::{AppError, AppResult};
use crate::settings::Settings;
use crate::state::{CoreState, blocking, model_path};
use crate::workspace;

#[tauri::command]
pub(crate) fn settings_get(core: CoreState) -> Settings {
    core.settings.lock().unwrap().clone()
}

#[tauri::command]
pub(crate) fn settings_set(core: CoreState, mut settings: Settings) {
    let mut current = core.settings.lock().unwrap();
    // The allowed clients are the host's to change (approval cards, Forget), so a front end
    // holding an older copy can't undo an answer the user just gave.
    settings.api_clients = std::mem::take(&mut current.api_clients);
    // So are the paired phones (the companion pairs and forgets them).
    settings.companion_devices = std::mem::take(&mut current.companion_devices);
    // And which models they may see (each model's Remote control switch).
    settings.companion_models = std::mem::take(&mut current.companion_models);
    *current = settings;
    drop(current);
    core.save_settings();
}

#[tauri::command]
pub(crate) fn themes_list(core: CoreState) -> Vec<Json> {
    core.store
        .custom_themes()
        .into_iter()
        .map(|(name, text)| json!({ "name": name, "json": text }))
        .collect()
}

#[tauri::command]
pub(crate) fn theme_save(core: CoreState, name: String, json: String) -> AppResult<()> {
    core.store
        .save_custom_theme(&name, &json)
        .map_err(AppError::new)
}

#[tauri::command]
pub(crate) fn theme_delete(core: CoreState, name: String) -> AppResult<()> {
    core.store.delete_custom_theme(&name).map_err(AppError::new)
}

/// Writes a theme the user exports to the file they chose in the save dialog.
#[tauri::command]
pub(crate) fn theme_export(path: PathBuf, json: String) -> AppResult<()> {
    serde_json::from_str::<Json>(&json).map_err(|e| AppError::new(format!("not a theme: {e}")))?;
    std::fs::write(&path, json).map_err(|e| AppError::new(format!("{}: {e}", path.display())))
}

/// Reads a theme file the user chose to import. Only small JSON files are accepted.
#[tauri::command]
pub(crate) fn theme_import(path: PathBuf) -> AppResult<String> {
    let meta =
        std::fs::metadata(&path).map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
    if meta.len() > 256 * 1024 {
        return Err(AppError::new("That file is too large to be a theme."));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
    serde_json::from_str::<Json>(&text).map_err(|e| AppError::new(format!("not a theme: {e}")))?;
    Ok(text)
}

#[tauri::command]
pub(crate) async fn secrets_list(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<workspace::project::SecretsView> {
    let core = core.inner().clone();
    blocking(move || {
        let pass = core.passphrase.lock().unwrap().clone();
        workspace::project::list(&model_path(&core, id)?, pass.as_deref())
    })
    .await
}

#[tauri::command]
pub(crate) async fn secrets_unlock(
    core: CoreState<'_>,
    id: u64,
    passphrase: String,
) -> AppResult<workspace::project::SecretsView> {
    let core = core.inner().clone();
    blocking(move || {
        let view = workspace::project::list(&model_path(&core, id)?, Some(&passphrase))?;
        *core.passphrase.lock().unwrap() = Some(passphrase);
        Ok(view)
    })
    .await
}

#[tauri::command]
pub(crate) async fn secret_set(
    core: CoreState<'_>,
    id: u64,
    name: String,
    value: String,
    scope: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let pass = core.passphrase.lock().unwrap().clone();
        workspace::project::set(
            &model_path(&core, id)?,
            pass.as_deref(),
            &name,
            &value,
            &scope,
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn secret_delete(
    core: CoreState<'_>,
    id: u64,
    name: String,
    scope: String,
) -> AppResult<bool> {
    let core = core.inner().clone();
    blocking(move || {
        let pass = core.passphrase.lock().unwrap().clone();
        workspace::project::delete(&model_path(&core, id)?, pass.as_deref(), &name, &scope)
    })
    .await
}

/// Shows a value to the user, who confirmed it in the front end. Logged by name and time.
#[tauri::command]
pub(crate) async fn secret_unmask(core: CoreState<'_>, id: u64, name: String) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || {
        let pass = core.passphrase.lock().unwrap().clone();
        workspace::project::reveal(&model_path(&core, id)?, pass.as_deref(), &name, "unmask")
    })
    .await
}

/// Copies a value to the clipboard and clears it after 30 seconds if it is still there.
#[tauri::command]
pub(crate) async fn secret_copy(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    id: u64,
    name: String,
) -> AppResult<()> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    let core = core.inner().clone();
    let value = blocking(move || {
        let pass = core.passphrase.lock().unwrap().clone();
        workspace::project::reveal(&model_path(&core, id)?, pass.as_deref(), &name, "copy")
    })
    .await?;
    app.clipboard()
        .write_text(value.clone())
        .map_err(|e| AppError::new(e.to_string()))?;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(30));
        if app.clipboard().read_text().is_ok_and(|t| t == value) {
            let _ = app.clipboard().write_text(String::new());
        }
    });
    Ok(())
}

/// Approval cards waiting for an answer, for a front end that (re)loads.
#[tauri::command]
pub(crate) fn approvals_pending(core: CoreState) -> Vec<api::Card> {
    core.approvals.pending()
}

#[tauri::command]
pub(crate) fn approval_answer(
    core: CoreState,
    id: u64,
    answer: api::Answer,
    remember: bool,
) -> AppResult<()> {
    core.approvals.answer(id, answer, remember)
}

/// The clients connected to the local API, for the status bar.
#[tauri::command]
pub(crate) fn api_clients(core: CoreState) -> Vec<logos_api::server::ClientInfo> {
    core.api
        .lock()
        .unwrap()
        .as_ref()
        .map(|s| s.clients())
        .unwrap_or_default()
}

#[tauri::command]
pub(crate) fn api_disconnect(core: CoreState, session: u64) -> bool {
    let server = core.api.lock().unwrap();
    server.as_ref().is_some_and(|s| s.disconnect(session))
}

/// Forgets a client the user allowed for a project, with what it was allowed in advance.
#[tauri::command]
pub(crate) fn api_forget_client(core: CoreState, client: String, project: PathBuf) {
    core.settings
        .lock()
        .unwrap()
        .forget_api_client(&client, &project);
    core.save_settings();
}

/// The provider kinds Settings offers, from the capability layer's list.
#[tauri::command]
pub(crate) fn provider_kinds() -> Vec<Json> {
    logos_capabilities::ProviderKind::ALL
        .iter()
        .map(|k| {
            serde_json::json!({
                "kind": k,
                "label": k.label(),
                "decision": k.is_decision(),
                "defaultKeyName": k.default_key_name(),
                "needsEndpoint": k.needs_endpoint(),
            })
        })
        .collect()
}

/// Provider keys for Settings: names, and masked values where set.
#[tauri::command]
pub(crate) async fn provider_keys(
    core: CoreState<'_>,
    names: Vec<String>,
) -> AppResult<workspace::project::KeysView> {
    let core = core.inner().clone();
    blocking(move || {
        let pass = core.passphrase.lock().unwrap().clone();
        workspace::project::user_keys(pass.as_deref(), &names)
    })
    .await
}

#[tauri::command]
pub(crate) async fn provider_key_set(
    core: CoreState<'_>,
    name: String,
    value: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let pass = core.passphrase.lock().unwrap().clone();
        workspace::project::set_user_key(pass.as_deref(), &name, &value)
    })
    .await
}

#[tauri::command]
pub(crate) fn secrets_recent() -> Vec<String> {
    workspace::project::recent_access(8)
}
