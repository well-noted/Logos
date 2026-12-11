//! The embedded terminal in the bottom panel.

use crate::gabm;
use crate::session::AppResult;
use crate::state::{CoreState, blocking, model_path};
use crate::terminal;

#[tauri::command]
pub(crate) async fn terminal_info(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<terminal::TerminalInfo> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        core.terminals.info(id, &m, &gabm::key_names(&core))
    })
    .await
}

#[tauri::command]
pub(crate) async fn terminal_run(
    core: CoreState<'_>,
    id: u64,
    command: String,
    with_secrets: bool,
) -> AppResult<terminal::TerminalOutput> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let pass = core.passphrase.lock().unwrap().clone();
        let keys = gabm::key_names(&core);
        core.terminals
            .run(id, &m, &command, &keys, with_secrets, pass.as_deref())
    })
    .await
}
