//! The in-app assistant's conversations: their list, options and lifetime. Sending a message and
//! running a turn are in `crate::assistant`, which registers those commands itself.

use crate::assistant;
use crate::session::AppResult;
use crate::state::{CoreState, blocking};

#[tauri::command]
pub(crate) async fn assistant_state(
    core: CoreState<'_>,
    id: u64,
    session: Option<String>,
) -> AppResult<assistant::ProjectChat> {
    let core = core.inner().clone();
    blocking(move || assistant::state(&core, id, session)).await
}

#[tauri::command]
pub(crate) async fn assistant_sessions(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Vec<assistant::SessionSummary>> {
    let core = core.inner().clone();
    blocking(move || assistant::sessions(&core, id)).await
}

#[tauri::command]
pub(crate) async fn assistant_new_session(
    core: CoreState<'_>,
    id: u64,
    chart: Option<bool>,
) -> AppResult<assistant::ProjectChat> {
    let core = core.inner().clone();
    blocking(move || assistant::new_session(&core, id, chart.unwrap_or(false))).await
}

#[tauri::command]
pub(crate) async fn assistant_delete_session(
    core: CoreState<'_>,
    id: u64,
    session: String,
) -> AppResult<Vec<assistant::SessionSummary>> {
    let core = core.inner().clone();
    blocking(move || assistant::delete_session(&core, id, &session)).await
}

#[tauri::command]
pub(crate) async fn assistant_rename_session(
    core: CoreState<'_>,
    id: u64,
    session: String,
    title: String,
) -> AppResult<Vec<assistant::SessionSummary>> {
    let core = core.inner().clone();
    blocking(move || assistant::rename_session(&core, id, &session, &title)).await
}

#[tauri::command]
pub(crate) async fn assistant_set_options(
    core: CoreState<'_>,
    id: u64,
    session: Option<String>,
    mode: logos_capabilities::Mode,
    run_freely: Option<bool>,
    provider: Option<logos_capabilities::ProviderKind>,
    model: Option<String>,
) -> AppResult<assistant::ProjectChat> {
    let core = core.inner().clone();
    blocking(move || {
        assistant::set_options(
            &core,
            id,
            session,
            mode,
            run_freely.unwrap_or(false),
            provider,
            model,
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn assistant_fill(
    core: CoreState<'_>,
    id: u64,
    session: Option<String>,
    provider: Option<logos_capabilities::ProviderKind>,
    model: Option<String>,
) -> AppResult<assistant::ProjectChat> {
    let core = core.inner().clone();
    blocking(move || assistant::fill(&core, id, session, provider, model)).await
}
