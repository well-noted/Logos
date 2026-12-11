//! The code-generating editors' catalogs, previews and apply steps: Behavior, the environmental
//! processes (ecology), Equation in code, and the notebook analyses. Each preview says what the
//! model's code would become; each apply is one undo step.

use std::path::Path;

use serde_json::{Value as Json, json};

use crate::commands::notebooks::analysis_context_of;
use crate::editors;
use crate::experiments;
use crate::session::{AppError, AppResult};
use crate::state::{CoreState, blocking};

#[tauri::command]
pub(crate) fn behavior_catalog() -> logos_capabilities::behavior::ParadigmCatalog {
    logos_capabilities::behavior::catalog()
}

#[tauri::command]
pub(crate) async fn behavior_state(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<editors::behavior::EditorState> {
    let core = core.inner().clone();
    blocking(move || editors::behavior::state(&*core.sessions()?, id)).await
}

/// What renaming a model's behavior library names from before the rename would change.
#[tauri::command]
pub(crate) async fn behavior_rename_preview(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<editors::behavior::RenamePreview> {
    let core = core.inner().clone();
    blocking(move || editors::behavior::rename_preview(&*core.sessions()?, id)).await
}

#[tauri::command]
pub(crate) async fn behavior_rename(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<editors::behavior::EditorState> {
    let core = core.inner().clone();
    blocking(move || editors::behavior::rename(&*core.sessions()?, id)).await
}

#[tauri::command]
pub(crate) async fn behavior_rename_undo(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<editors::behavior::EditorState> {
    let core = core.inner().clone();
    blocking(move || editors::behavior::rename_undo(&*core.sessions()?, id)).await
}

#[tauri::command]
pub(crate) async fn behavior_preview(
    core: CoreState<'_>,
    id: u64,
    settings: logos_capabilities::behavior::BehaviorSettings,
    add_widgets: bool,
) -> AppResult<editors::behavior::Preview> {
    let core = core.inner().clone();
    blocking(move || editors::behavior::preview(&*core.sessions()?, id, &settings, add_widgets))
        .await
}

#[tauri::command]
pub(crate) async fn behavior_apply(
    core: CoreState<'_>,
    id: u64,
    settings: logos_capabilities::behavior::BehaviorSettings,
    add_widgets: bool,
) -> AppResult<editors::behavior::EditorState> {
    let core = core.inner().clone();
    blocking(move || editors::behavior::apply(&*core.sessions()?, id, &settings, add_widgets)).await
}

#[tauri::command]
pub(crate) async fn behavior_wire(
    core: CoreState<'_>,
    id: u64,
    breed: String,
    place: String,
) -> AppResult<editors::behavior::EditorState> {
    let core = core.inner().clone();
    blocking(move || editors::behavior::wire(&*core.sessions()?, id, &breed, &place)).await
}

#[tauri::command]
pub(crate) fn ecology_catalog() -> logos_capabilities::ecology::EcologyCatalog {
    logos_capabilities::ecology::catalog()
}

#[tauri::command]
pub(crate) async fn ecology_state(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<editors::ecology::EditorState> {
    let core = core.inner().clone();
    blocking(move || editors::ecology::state(&*core.sessions()?, id)).await
}

#[tauri::command]
pub(crate) async fn ecology_preview(
    core: CoreState<'_>,
    id: u64,
    settings: logos_capabilities::ecology::EcologySettings,
    add_widgets: bool,
) -> AppResult<editors::ecology::Preview> {
    let core = core.inner().clone();
    blocking(move || editors::ecology::preview(&*core.sessions()?, id, &settings, add_widgets))
        .await
}

#[tauri::command]
pub(crate) async fn ecology_apply(
    core: CoreState<'_>,
    id: u64,
    settings: logos_capabilities::ecology::EcologySettings,
    add_widgets: bool,
) -> AppResult<editors::ecology::EditorState> {
    let core = core.inner().clone();
    blocking(move || editors::ecology::apply(&*core.sessions()?, id, &settings, add_widgets)).await
}

/// A starting configuration for one process with one model.
#[tauri::command]
pub(crate) fn ecology_starter(
    process: String,
    model: logos_capabilities::ecology::ProcessModel,
) -> AppResult<logos_capabilities::ecology::EcologySettings> {
    editors::ecology::starter(&process, model).map_err(AppError::new)
}

/// After an undo or redo of the model: writes the process files that go with its text now.
#[tauri::command]
pub(crate) async fn ecology_sync_files(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<editors::ecology::EditorState> {
    let core = core.inner().clone();
    blocking(move || editors::ecology::sync_files(&*core.sessions()?, id)).await
}

#[tauri::command]
pub(crate) fn equation_catalog() -> logos_capabilities::equation::EquationCatalog {
    logos_capabilities::equation::catalog()
}

#[tauri::command]
pub(crate) async fn equation_state(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<logos_capabilities::equation::EquationState> {
    let core = core.inner().clone();
    blocking(move || editors::equation::state(&*core.sessions()?, id)).await
}

#[tauri::command]
pub(crate) async fn equation_preview(
    core: CoreState<'_>,
    id: u64,
    params: logos_capabilities::equation::EquationParams,
) -> AppResult<logos_capabilities::equation::EquationPreview> {
    let core = core.inner().clone();
    blocking(move || editors::equation::preview(&*core.sessions()?, id, &params)).await
}

#[tauri::command]
pub(crate) async fn equation_apply(
    core: CoreState<'_>,
    id: u64,
    params: logos_capabilities::equation::EquationParams,
) -> AppResult<editors::equation::Applied> {
    let core = core.inner().clone();
    blocking(move || editors::equation::apply(&*core.sessions()?, id, &params)).await
}

#[tauri::command]
pub(crate) async fn behavior_tournament(
    core: CoreState<'_>,
    id: u64,
    params: logos_capabilities::behavior::BehaviorTournamentParams,
) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || editors::behavior::tournament(&*core.sessions()?, id, &params)).await
}

#[tauri::command]
pub(crate) fn analysis_catalog() -> logos_capabilities::notebook::AnalysisCatalogOutput {
    logos_capabilities::notebook::analysis_catalog()
}

/// What the analysis picker offers for the open model: its experiments with their metrics,
/// swept variables and past results, and analyses suited to its decision rules.
#[tauri::command]
pub(crate) async fn analysis_context(core: CoreState<'_>, id: u64) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let path = s.get(id)?.path.clone();
        let text = s.text_of(&path).unwrap_or_default();
        let exps = experiments::list(&path, &text)?;
        let past = experiments::past(&path);
        let dir = path.parent().unwrap_or(Path::new("."));
        let mut recommendations: Vec<Json> = logos_nlogox::Nlogox::parse(&text)
            .ok()
            .and_then(|n| logos_capabilities::behavior::saved_settings(dir, &n).ok().flatten())
            .map(|b| logos_capabilities::behavior::recommendations(&b))
            .unwrap_or_default();
        // Suggestions from each experiment: how many runs are enough (when settings repeat) and
        // which runs stopped before the time limit (with a stop condition).
        for e in &exps {
            let replicate = e
                .variables
                .iter()
                .map(|(n, _)| n.as_str())
                .find(|n| n.to_ascii_lowercase().contains("replicate"));
            let suggested = [
                logos_capabilities::notebook::replicates_suggestion(e.repetitions, replicate),
                logos_capabilities::notebook::runs_finished_suggestion(&e.exit_condition),
            ];
            for r in suggested.into_iter().flatten() {
                if !recommendations.contains(&r) {
                    recommendations.push(r);
                }
            }
        }
        Ok(json!({
            "experiments": exps.iter().map(|e| json!({
                "name": e.name,
                "metrics": e.metrics,
                "variables": e.variables,
                "design": e.settings.design.is_active(),
            })).collect::<Vec<_>>(),
            "results": past.iter().map(|r| json!({
                "experiment": r.experiment, "dir": r.dir, "created": r.created, "complete": r.complete,
                "runCount": r.run_count, "saved": r.saved,
            })).collect::<Vec<_>>(),
            "recommendations": recommendations,
        }))
    })
    .await
}

/// The cells an analysis would add, for the picker's preview. With the open model's `id` and
/// the `experiment`, the experiment's design goes in too, so a sensitivity analysis previews
/// the cell it will add rather than "No sampling design".
#[tauri::command]
pub(crate) fn analysis_preview(
    core: CoreState,
    item: logos_capabilities::notebook::AnalysisItem,
    kernel: String,
    metrics: Vec<String>,
    variables: Vec<String>,
    id: Option<u64>,
    experiment: Option<String>,
) -> Vec<(String, String)> {
    let design = id
        .zip(experiment)
        .and_then(|(id, e)| analysis_context_of(&core, id, &e).ok())
        .and_then(|(_, cx)| cx.design);
    logos_capabilities::notebook::analysis_cells(
        &item,
        &kernel,
        &metrics,
        &variables,
        design.as_ref(),
    )
}
