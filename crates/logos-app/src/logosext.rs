//! Logos IDE extensions in the app: the folders under `extensions` in Logos's
//! configuration folder, each with a `logos-ext.toml`. Their analysis templates join the
//! catalog; their snippets and commands are listed for the command palette.

use std::path::{Path, PathBuf};

use logos_capabilities::ideext::{self, Action, IdeExtension, MANIFEST};
use serde::Serialize;

use crate::session::{AppError, AppResult};
use crate::state::Core;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogosExtensions {
    /// Where extensions are kept; `None` when there is no configuration folder.
    pub folder: Option<PathBuf>,
    pub extensions: Vec<IdeExtension>,
}

pub fn root() -> Option<PathBuf> {
    logos_secrets::config_dir().map(|d| d.join("extensions"))
}

/// Reads every extension and puts the templates of those turned on in the catalog.
pub fn load(core: &Core) -> LogosExtensions {
    let disabled = core
        .settings
        .lock()
        .unwrap()
        .disabled_ide_extensions
        .clone();
    let folder = root();
    let extensions = folder
        .as_deref()
        .map(|r| ideext::load_all(r, &disabled))
        .unwrap_or_default();
    ideext::register(&extensions);
    LogosExtensions { folder, extensions }
}

/// Copies files and folders, leaving out links and hidden entries such as `.git`.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let kind = entry.file_type()?;
        let dest = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &dest)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &dest)?;
        }
    }
    Ok(())
}

/// Copies the extension in `from` into the extensions folder under its id. With an extension
/// of that id already there, `replace` decides; without it the error says so.
pub fn add(core: &Core, from: &Path, replace: bool) -> AppResult<LogosExtensions> {
    let root = root().ok_or_else(|| AppError::new("Logos has no configuration folder."))?;
    if !from.join(MANIFEST).is_file() {
        return Err(AppError::new(format!(
            "{} has no {MANIFEST}.",
            from.display()
        )));
    }
    let ext = ideext::load(from);
    if !ext.problems.is_empty() {
        return Err(AppError::new(format!(
            "The extension has problems:\n{}",
            ext.problems.join("\n")
        )));
    }
    let dest = root.join(&ext.id);
    if from.canonicalize().ok() == dest.canonicalize().ok() {
        return Ok(load(core));
    }
    if dest.exists() {
        if !replace {
            return Err(AppError::new(format!(
                "An extension with the id \"{}\" is already installed.",
                ext.id
            )));
        }
        std::fs::remove_dir_all(&dest).map_err(|e| AppError::new(e.to_string()))?;
    }
    copy_tree(from, &dest).map_err(|e| AppError::new(e.to_string()))?;
    Ok(load(core))
}

pub fn remove(core: &Core, id: &str) -> AppResult<LogosExtensions> {
    let ext = find(core, id)?;
    std::fs::remove_dir_all(&ext.dir).map_err(|e| AppError::new(e.to_string()))?;
    Ok(load(core))
}

fn find(core: &Core, id: &str) -> AppResult<IdeExtension> {
    load(core)
        .extensions
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| AppError::new(format!("No extension has the id \"{id}\".")))
}

/// The file a command opens, checked against the loaded extension, so the front end can only
/// open what an extension's manifest names.
pub fn command_file(core: &Core, id: &str, command: &str) -> AppResult<PathBuf> {
    let ext = find(core, id)?;
    match ext
        .commands
        .iter()
        .find(|c| c.id == command)
        .map(|c| &c.action)
    {
        Some(Action::File { path }) if ext.enabled => Ok(path.clone()),
        _ => Err(AppError::new(format!(
            "{id} has no file command \"{command}\"."
        ))),
    }
}
