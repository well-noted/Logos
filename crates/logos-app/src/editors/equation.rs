//! The Equation in code tab's commands: what putting an equation (a landscape update procedure or
//! a library reporter) in the model's code would change, doing it as one undo step, and which equations the model has already.
//!
//! The work is `logos_capabilities::equation`'s (the `equation.*` capabilities), the same code the
//! assistant and the API use; this only runs it on the open document, as the behavior editor does.

use logos_capabilities::equation::{self as eq, EquationParams};
use serde::Serialize;

use crate::session::{AppError, AppResult, Sessions};

fn err(e: logos_capabilities::CallError) -> AppError {
    AppError::new(e.message)
}

fn model_text(sessions: &Sessions, id: u64) -> AppResult<(std::path::PathBuf, String)> {
    let path = sessions.get(id)?.path.clone();
    let text = sessions
        .text_of(&path)
        .ok_or_else(|| AppError::new("The model isn't open."))?;
    Ok((path, text))
}

pub fn state(sessions: &Sessions, id: u64) -> AppResult<eq::EquationState> {
    let (path, text) = model_text(sessions, id)?;
    eq::read_state(&path, &text).map_err(err)
}

/// What applying would write and change, without writing anything.
pub fn preview(
    sessions: &Sessions,
    id: u64,
    params: &EquationParams,
) -> AppResult<eq::EquationPreview> {
    let (path, text) = model_text(sessions, id)?;
    eq::preview_for(&path, &text, params).map_err(err)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    /// `patch-layer`, `reporter` or `page-only`.
    pub kind: eq::EquationKind,
    /// The library files beside the model (`wrote` is false for one that was already there).
    pub files: Vec<logos_capabilities::behavior::AddedFile>,
    pub procedure: String,
    pub added_variables: Vec<String>,
    pub setup_call: Option<String>,
    /// How the model calls a reporter equation, with the arguments given.
    pub call_template: Option<String>,
    pub notes: Vec<String>,
    pub summary: String,
    pub state: eq::EquationState,
}

/// Copies the library files beside the model and puts the equation in its code as one undo step
/// (Edit > Undo removes the include, the variable, the procedure and its call; the copied files
/// stay, as `ecology.nls` does). Nothing is written when a check fails, files are copied only
/// with an edit, and they are removed again if the edit fails.
pub fn apply(sessions: &Sessions, id: u64, params: &EquationParams) -> AppResult<Applied> {
    let (path, text) = model_text(sessions, id)?;
    let prepared = eq::prepare(&path, &text, params).map_err(err)?;
    // A reporter whose library file the model includes already changes nothing: no undo step.
    prepared.run(
        || sessions.edit_as(id, "user", &mut |n| prepared.edit(n).map_err(|e| e.message)),
        err,
    )?;
    Ok(Applied {
        kind: prepared.kind(),
        files: prepared.files.clone(),
        procedure: prepared.procedure().to_owned(),
        added_variables: prepared.added_variables(),
        setup_call: prepared.setup_call(),
        call_template: prepared.call_template(),
        notes: prepared.notes(),
        summary: prepared.summary.clone(),
        state: state(sessions, id)?,
    })
}
