//! The Behavior editor's commands: what applying settings would change, applying
//! them as one undo step, adding the generated procedures' calls to `setup` and `go`,
//! tournaments, and renaming a model's library names from before the rename (and undoing that).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use logos_capabilities::behavior::{
    self as b, BehaviorSettings, BehaviorState, BehaviorTournamentParams,
};
use logos_nlogox::Nlogox;
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::llmbridge::{Spot, insert_line};
use crate::session::{AppError, AppResult, Sessions};

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::new(e.to_string())
}

/// The editor's view: the saved settings and wiring, and the model's breeds to choose from.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorState {
    #[serde(flatten)]
    pub state: BehaviorState,
    pub breeds: Vec<String>,
    /// Whether this model's library names were renamed in this session, which can be undone.
    pub renamed: bool,
}

fn editor_state(path: &Path, text: &str) -> AppResult<EditorState> {
    let state = b::read_state(path, text).map_err(|e| AppError::new(e.message))?;
    let code = Nlogox::parse(text)
        .ok()
        .and_then(|n| n.code().ok())
        .unwrap_or_default();
    let mut breeds = vec!["turtles".to_owned()];
    breeds.extend(
        logos_syntax::structure_of([code.as_str()])
            .breeds
            .into_iter()
            .filter(|b| !b.is_link)
            .map(|b| b.name.to_ascii_lowercase()),
    );
    Ok(EditorState {
        state,
        breeds,
        renamed: renamed(path),
    })
}

fn model_text(sessions: &Sessions, id: u64) -> AppResult<(std::path::PathBuf, String)> {
    let path = sessions.get(id)?.path.clone();
    let text = sessions
        .text_of(&path)
        .ok_or_else(|| AppError::new("The model isn't open."))?;
    Ok((path, text))
}

pub fn state(sessions: &Sessions, id: u64) -> AppResult<EditorState> {
    let (path, text) = model_text(sessions, id)?;
    editor_state(&path, &text)
}

/// The settings sent from the editor, readied for the model: its naming, and the names its own
/// code already has checked against the library's.
fn ready(path: &Path, n: &Nlogox, settings: &BehaviorSettings) -> AppResult<BehaviorSettings> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut s = settings.clone();
    b::prepare(&mut s, dir, n).map_err(AppError::new)?;
    Ok(s)
}

/// The settings on disk the model was last applied with.
fn previous(path: &Path, n: &Nlogox) -> Option<BehaviorSettings> {
    let dir = path.parent().unwrap_or(Path::new("."));
    b::saved_settings(dir, n).ok().flatten()
}

/// What applying `settings` would write, without writing it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// The `behavior.nls` that would be written.
    pub nls: String,
    /// The model's changes, by element.
    pub change: logos_capabilities::Change,
    pub added_widgets: Vec<String>,
}

pub fn preview(
    sessions: &Sessions,
    id: u64,
    settings: &BehaviorSettings,
    add_widgets: bool,
) -> AppResult<Preview> {
    let (path, text) = model_text(sessions, id)?;
    let mut n = Nlogox::parse(&text).map_err(err)?;
    let settings = ready(&path, &n, settings)?;
    let prev = previous(&path, &n);
    let added_widgets =
        b::apply_to_nlogox_from(&mut n, prev.as_ref(), &settings, add_widgets).map_err(err)?;
    Ok(Preview {
        nls: b::generate_nls(&settings),
        change: logos_capabilities::Change::between(
            &path,
            "Apply the behavior settings".into(),
            &text,
            n.text(),
        ),
        added_widgets,
    })
}

/// Writes `behavior.toml` and `behavior.nls`, and adds the include, the breed variables and the
/// parameter widgets to the model as one undo step.
pub fn apply(
    sessions: &Sessions,
    id: u64,
    settings: &BehaviorSettings,
    add_widgets: bool,
) -> AppResult<EditorState> {
    let (path, text) = model_text(sessions, id)?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let current = Nlogox::parse(&text).map_err(err)?;
    let settings = ready(&path, &current, settings)?;
    let prev = previous(&path, &current);
    b::write_files(dir, &settings, true).map_err(err)?;
    sessions.edit_as(id, "user", &mut |n| {
        let added = b::apply_to_nlogox_from(n, prev.as_ref(), &settings, add_widgets)?;
        Ok(if added.is_empty() {
            "Applied the behavior settings".to_owned()
        } else {
            format!(
                "Applied the behavior settings and added {}",
                added.join(", ")
            )
        })
    })?;
    state(sessions, id)
}

/// Adds one of the decision steps for `breed` to the model: `init` to `setup` (before
/// `reset-ticks`), `decide` and `observe` to `go` (before `tick`).
pub fn wire(sessions: &Sessions, id: u64, breed: &str, place: &str) -> AppResult<EditorState> {
    let (path, text) = model_text(sessions, id)?;
    let n = Nlogox::parse(&text).map_err(err)?;
    let mut settings = previous(&path, &n).unwrap_or_default();
    settings.legacy = b::uses_legacy_names(&n.code().unwrap_or_default());
    let cfg = settings
        .breeds
        .get(breed)
        .ok_or_else(|| AppError::new(format!("Apply the settings for {breed} first.")))?;
    let names = settings.breed_names(breed);
    let (proc, line, spot) = match place {
        "init" => ("setup", names.init, Spot::Before(&["reset-ticks"])),
        "decide" => (
            "go",
            format!("ask {breed} [ {} ]", names.decide),
            Spot::Before(&["tick"]),
        ),
        "observe" => (
            "go",
            format!(
                "ask {breed} [ {} ({}) ]",
                names.observe,
                cfg.payoff_reporter.trim()
            ),
            Spot::Before(&["tick"]),
        ),
        _ => return Err(AppError::new("unknown place")),
    };
    sessions.edit_as(id, "user", &mut |m| {
        let code = m.code().map_err(|e| e.to_string())?;
        let new = insert_line(&code, proc, &line, spot).ok_or_else(|| {
            format!("The model has no {proc} procedure written over several lines; add this line to the procedure that should run it: {line}")
        })?;
        m.set_code(&new).map_err(|e| e.to_string())?;
        Ok(format!("Added {line} to {proc}"))
    })?;
    state(sessions, id)
}

pub fn tournament(
    sessions: &Sessions,
    id: u64,
    params: &BehaviorTournamentParams,
) -> AppResult<Json> {
    let (path, _) = model_text(sessions, id)?;
    let mut made = None;
    sessions.edit_as(id, "user", &mut |n| {
        let t = b::configure_tournament(&path, n, params).map_err(|e| e.message)?;
        let summary = format!("Set up the decision-model tournament {}", t.0);
        made = Some(t);
        Ok(summary)
    })?;
    let (experiment, variable, swept, metrics, analyses) =
        made.ok_or_else(|| AppError::new("The tournament wasn't set up."))?;
    Ok(json!({
        "experiment": experiment,
        "variable": variable,
        "sweptParadigms": swept,
        "metrics": metrics,
        "analyses": analyses,
        "runs": swept.len() * params.repetitions.max(1) as usize,
    }))
}

/// Renames done in this session, by model, for "Undo the rename".
static RENAMED: LazyLock<Mutex<BTreeMap<PathBuf, b::Rename>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// A file a rename changes or adds, with its changed lines.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamedFileView {
    pub path: String,
    pub added: bool,
    pub lines: Vec<logos_capabilities::diff::DiffLine>,
}

/// What renaming the library's names would change, for the editor to show as one diff.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreview {
    pub names: BTreeMap<String, String>,
    pub change: logos_capabilities::Change,
    pub files: Vec<RenamedFileView>,
    pub skipped: Vec<String>,
    pub left: Vec<String>,
}

pub fn rename_preview(sessions: &Sessions, id: u64) -> AppResult<RenamePreview> {
    let (path, text) = model_text(sessions, id)?;
    let plan = b::plan_rename(&path, &text).map_err(AppError::new)?;
    let summary = "Rename the library names".to_owned();
    Ok(RenamePreview {
        change: logos_capabilities::Change::between(
            &path,
            summary,
            &plan.model_before,
            &plan.model_after,
        ),
        files: plan
            .files
            .iter()
            .map(|f| RenamedFileView {
                path: f.path.clone(),
                added: f.before.is_none(),
                lines: logos_capabilities::diff::line_diff(
                    f.before.as_deref().unwrap_or(""),
                    &f.after,
                    1,
                    1,
                ),
            })
            .collect(),
        names: plan.names,
        skipped: plan.skipped,
        left: plan.left,
    })
}

/// Renames the library's names: the model as one undo step, and the files beside it, kept so
/// that [`rename_undo`] can put them back. The model is saved with them, so that what is on disk
/// stays in step (its experiments' analyses and notebooks use the names it has); a model with
/// unsaved edits is saved first by the user.
pub fn rename(sessions: &Sessions, id: u64) -> AppResult<EditorState> {
    if sessions.get(id)?.is_dirty() {
        return Err(AppError::new(
            "Save the model first. The rename saves it together with the files beside it.",
        ));
    }
    let (path, text) = model_text(sessions, id)?;
    let plan = b::plan_rename(&path, &text).map_err(AppError::new)?;
    let dir = path.parent().unwrap_or(Path::new("."));
    sessions.edit_as(id, "user", &mut |n| {
        *n = Nlogox::parse(&plan.model_after).map_err(|e| e.to_string())?;
        Ok("Renamed the library names".to_owned())
    })?;
    b::write_rename(dir, &plan).map_err(AppError::new)?;
    sessions.save(id)?;
    RENAMED.lock().unwrap().insert(path.clone(), plan);
    state(sessions, id)
}

/// Puts back the files of the last rename of this model and the model as it was (one more undo
/// step, saved), if the model hasn't changed since.
pub fn rename_undo(sessions: &Sessions, id: u64) -> AppResult<EditorState> {
    let (path, text) = model_text(sessions, id)?;
    let plan = RENAMED
        .lock()
        .unwrap()
        .get(&path)
        .cloned()
        .ok_or_else(|| AppError::new("This model wasn't renamed in this session."))?;
    if text != plan.model_after {
        return Err(AppError::new(
            "The model changed after the rename. Undo those changes first, then undo the rename.",
        ));
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    b::undo_rename(dir, &plan).map_err(AppError::new)?;
    sessions.edit_as(id, "user", &mut |n| {
        *n = Nlogox::parse(&plan.model_before).map_err(|e| e.to_string())?;
        Ok("Undid the rename of the library names".to_owned())
    })?;
    sessions.save(id)?;
    RENAMED.lock().unwrap().remove(&path);
    state(sessions, id)
}

/// Whether this model was renamed in this session, so the editor can offer to undo it.
pub fn renamed(path: &Path) -> bool {
    RENAMED.lock().unwrap().contains_key(path)
}
