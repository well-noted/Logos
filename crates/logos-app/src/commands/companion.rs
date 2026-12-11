//! The mobile companion's settings: starting and stopping it, pairing codes, revoking a phone, a
//! phone's level, and remote control of an open model.

use std::sync::Arc;

use serde_json::json;

use crate::companion;
use crate::session::{AppError, AppResult};
use crate::state::{Core, CoreState, model_path};

pub(crate) fn companion_of(core: &Core) -> AppResult<Arc<companion::Companion>> {
    core.companion
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| AppError::new("The companion isn't ready."))
}

#[tauri::command]
pub(crate) fn companion_status(core: CoreState) -> AppResult<companion::Status> {
    Ok(companion_of(&core)?.status(companion::lan_address()))
}

/// Starts the companion on the port in the settings, or `port` when given (and saved).
#[tauri::command]
pub(crate) fn companion_start(core: CoreState, port: Option<u16>) -> AppResult<companion::Status> {
    let c = companion_of(&core)?;
    let port = match port {
        Some(p) => {
            core.settings.lock().unwrap().companion_port = p;
            core.save_settings();
            p
        }
        None => core.settings.lock().unwrap().companion_port,
    };
    let port = if port == 0 {
        companion::DEFAULT_PORT
    } else {
        port
    };
    c.start("0.0.0.0", port).map_err(|e| {
        AppError::new(format!(
            "The companion couldn't listen on port {port}: {e}. Choose another port."
        ))
    })?;
    Ok(c.status(companion::lan_address()))
}

#[tauri::command]
pub(crate) fn companion_stop(core: CoreState) -> AppResult<companion::Status> {
    let c = companion_of(&core)?;
    c.stop();
    Ok(c.status(companion::lan_address()))
}

#[tauri::command]
pub(crate) fn companion_new_code(core: CoreState) -> AppResult<companion::Status> {
    let c = companion_of(&core)?;
    c.new_pairing();
    Ok(c.status(companion::lan_address()))
}

#[tauri::command]
pub(crate) fn companion_revoke(core: CoreState, id: String) -> AppResult<companion::Status> {
    let c = companion_of(&core)?;
    c.revoke(&id);
    Ok(c.status(companion::lan_address()))
}

/// Whether a model's Remote control is on: paired phones see only those models. Kept by file,
/// so it is still on when the model is opened again.
#[tauri::command]
pub(crate) fn model_remote(core: CoreState, id: u64) -> AppResult<bool> {
    let path = model_path(&core, id)?;
    Ok(core
        .settings
        .lock()
        .unwrap()
        .companion_models
        .contains(&path))
}

#[tauri::command]
pub(crate) fn model_set_remote(core: CoreState, id: u64, on: bool) -> AppResult<bool> {
    let path = model_path(&core, id)?;
    {
        let mut s = core.settings.lock().unwrap();
        s.companion_models.retain(|p| p != &path);
        if on {
            s.companion_models.push(path);
        }
    }
    core.save_settings();
    (core.emit)("companion-models", json!({}));
    Ok(on)
}

/// What a paired phone may do (View, View and run, Edit).
#[tauri::command]
pub(crate) fn companion_set_level(
    core: CoreState,
    id: String,
    level: companion::Level,
) -> AppResult<companion::Status> {
    let c = companion_of(&core)?;
    c.set_level(&id, level);
    Ok(c.status(companion::lan_address()))
}
