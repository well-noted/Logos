//! A running model: the view and its frames, commands and buttons, stepping and running, values
//! and speed, recording, HubNet, and the per-agent and per-patch data the views read.

use std::sync::Arc;

use logos_nlogox::WidgetValue;
use serde_json::{Value as Json, json};
use tauri::ipc::{Channel, InvokeResponseBody};

use crate::commands::companion::companion_of;
use crate::session::{self, AppResult};
use crate::state::{CoreState, blocking};
use crate::view3d;

#[tauri::command]
pub(crate) async fn model_attach_view(
    core: CoreState<'_>,
    id: u64,
    channel: Channel,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        // The phones' live views get the same frames (`companion::Hub::offer_frame`).
        let phones = companion_of(&core).ok().map(|c| c.hub());
        // At most FRAMES_IN_FLIGHT frames wait for the page at once; newer ones replace the
        // waiting frame of their kind (`framepace`), so a page that falls behind can't make the
        // app hold every frame of a long run.
        let pacer = Arc::new(view3d::framepace::FramePacer::new(
            channel.id(),
            FRAMES_IN_FLIGHT,
            Box::new(move |bytes: Vec<u8>| {
                let _ = channel.send(InvokeResponseBody::Raw(bytes));
            }),
        ));
        core.frame_pacers.lock().unwrap().insert(id, pacer.clone());
        let sink: session::FrameSink = Arc::new(move |bytes: Vec<u8>| {
            if let Some(hub) = &phones {
                hub.offer_frame(id, &bytes);
            }
            pacer.offer(bytes);
        });
        core.sessions()?.attach_view(id, sink)
    })
    .await
}

/// View, agent and overlay frames that may be on their way to the page at once (`framepace`).
const FRAMES_IN_FLIGHT: usize = 3;

/// The page has taken a frame sent on the view channel `channel` (`model_attach_view`).
#[tauri::command]
pub(crate) fn model_frame_ack(core: CoreState<'_>, id: u64, channel: u32) {
    let pacer = core.frame_pacers.lock().unwrap().get(&id).cloned();
    if let Some(p) = pacer {
        p.ack(channel);
    }
}

#[tauri::command]
pub(crate) async fn model_command(
    core: CoreState<'_>,
    id: u64,
    source: String,
    agents: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        core.sessions()?
            .command(id, &session::for_agents(&agents, &source))
    })
    .await
}

#[tauri::command]
pub(crate) async fn model_press(core: CoreState<'_>, id: u64, index: usize) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.press_button(id, index)).await
}

#[tauri::command]
pub(crate) async fn model_step(core: CoreState<'_>, id: u64) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.step(id)).await
}

/// Runs an experiment's go on the Interface tab for up to `steps` steps, or until it stops itself
/// or `stop_when` reports true, as a forever button runs (watching a run).
#[tauri::command]
pub(crate) async fn model_run_steps(
    core: CoreState<'_>,
    id: u64,
    source: String,
    steps: Option<u64>,
    stop_when: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.run_steps(id, &source, steps, &stop_when)).await
}

#[tauri::command]
pub(crate) async fn model_stop(core: CoreState<'_>, id: u64) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.stop(id)).await
}

#[tauri::command]
pub(crate) async fn model_user_reply(
    core: CoreState<'_>,
    id: u64,
    request: u64,
    answer: Json,
    halt: bool,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.user_reply(id, request, answer, halt)).await
}

#[tauri::command]
pub(crate) async fn model_record_start(
    core: CoreState<'_>,
    id: u64,
    path: String,
    every_ticks: Option<u64>,
    clicks: Option<String>,
) -> AppResult<Option<Json>> {
    let core = core.inner().clone();
    let pulses = clicks.as_deref() == Some("pulse");
    blocking(move || {
        core.sessions()?
            .record_start(id, std::path::Path::new(&path), every_ticks, pulses)
    })
    .await
}

/// The pointer over the model's 2D view, in world coordinates (`session::mouse`).
#[tauri::command]
pub(crate) async fn model_mouse(
    core: CoreState<'_>,
    id: u64,
    inside: bool,
    down: bool,
    x: f64,
    y: f64,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.mouse(id, inside, down, x, y)).await
}

/// Starts a new journal of the model's run, at setup.
#[tauri::command]
pub(crate) async fn model_journal_start(core: CoreState<'_>, id: u64) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.journal_start(id)).await
}

/// Replays the run's journal so far, or the one a recording left in `path`.
#[tauri::command]
pub(crate) async fn model_replay(
    core: CoreState<'_>,
    id: u64,
    path: Option<String>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let journal = match path {
            Some(p) => Some(session::Sessions::read_journal(std::path::Path::new(&p))?),
            None => None,
        };
        core.sessions()?.replay(id, journal)
    })
    .await
}

#[tauri::command]
pub(crate) async fn model_record_stop(core: CoreState<'_>, id: u64) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.record_stop(id)).await
}

#[tauri::command]
pub(crate) async fn model_hubnet(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Option<logos_bridge_client::HubNetServer>> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.hubnet(id)).await
}

#[tauri::command]
pub(crate) async fn model_hubnet_kick(
    core: CoreState<'_>,
    id: u64,
    client: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.hubnet_kick(id, &client)).await
}

#[tauri::command]
pub(crate) async fn model_set_value(
    core: CoreState<'_>,
    id: u64,
    index: usize,
    value: WidgetValue,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.set_value(id, index, &value)).await
}

#[tauri::command]
pub(crate) async fn model_speed(core: CoreState<'_>, id: u64, speed: u64) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        core.sessions()?.set_speed(id, speed)?;
        // The phones' speed sliders follow (the companion's `model-speed`).
        (core.emit)(
            "model-speed",
            json!({ "model": id, "speed": speed.min(100) }),
        );
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn model_view_updates(
    core: CoreState<'_>,
    id: u64,
    on_ticks: bool,
    mode: Option<String>,
) -> AppResult<()> {
    let core = core.inner().clone();
    let updates = session::ViewUpdates::named(mode.as_deref(), on_ticks);
    blocking(move || core.sessions()?.set_view_updates(id, updates)).await
}

#[tauri::command]
pub(crate) async fn model_observe(
    core: CoreState<'_>,
    id: u64,
    reporters: Vec<String>,
) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.observe(id, &reporters)).await
}

#[tauri::command]
pub(crate) async fn model_patch_grid(
    core: CoreState<'_>,
    id: u64,
    reporters: Vec<String>,
) -> AppResult<tauri::ipc::Response> {
    let core = core.inner().clone();
    blocking(move || {
        Ok(tauri::ipc::Response::new(
            core.sessions()?.patch_grid(id, &reporters)?,
        ))
    })
    .await
}

/// The turtles as the engine holds them now (`view3d::landscape::encode_agents`' bytes), for the 3D view.
#[tauri::command]
pub(crate) async fn model_agent_state(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<tauri::ipc::Response> {
    let core = core.inner().clone();
    blocking(move || Ok(tauri::ipc::Response::new(core.sessions()?.agent_state(id)?))).await
}

/// The network view's read: the nodes' and the links' columns from one observe (`Sessions::network_columns` says the bytes), so the links
/// name only nodes the same moment lists.
#[tauri::command]
pub(crate) async fn model_network_columns(
    core: CoreState<'_>,
    id: u64,
    node_agents: String,
    node_reporters: Vec<view3d::agentcols::ColumnAsk>,
    breeds: Vec<String>,
    link_reporters: Vec<view3d::agentcols::ColumnAsk>,
) -> AppResult<tauri::ipc::Response> {
    let core = core.inner().clone();
    blocking(move || {
        Ok(tauri::ipc::Response::new(
            core.sessions()?.network_columns(
                id,
                &node_agents,
                &node_reporters,
                &breeds,
                &link_reporters,
            )?,
        ))
    })
    .await
}

/// The lists a model reports for the 3D conversation view (`view3d::listcols::encode`'s JSON): a value for each turn, from reporters that only read.
#[tauri::command]
pub(crate) async fn model_list_columns(
    core: CoreState<'_>,
    id: u64,
    reporters: Vec<view3d::listcols::ListAsk>,
) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.list_columns(id, &reporters)).await
}

/// The model's turtle shapes, in the order agent frames number them.
#[tauri::command]
pub(crate) async fn model_turtle_shapes(core: CoreState<'_>, id: u64) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.turtle_shapes(id)).await
}

/// The 3D tab's player follows the run's ticks: a model with no monitors observes `ticks` in its runs (from the next run on) and sends
/// `model-ticks` {model, ticks} as it goes. Only what is read changes.
#[tauri::command]
pub(crate) async fn model_watch_ticks(core: CoreState<'_>, id: u64, on: bool) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.watch_ticks(id, on)).await
}

/// "Pause when": ends a forever run when the reporter reports true; empty for none.
#[tauri::command]
pub(crate) async fn model_pause_when(
    core: CoreState<'_>,
    id: u64,
    condition: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.set_pause_when(id, &condition)).await
}
