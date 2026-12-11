//! Model flowcharts and the Info tab's media: reading and laying out charts, proposals, building
//! code from a chart, renaming, watching a chart's reporters during a run, and images and videos
//! in the Info text.

use std::path::PathBuf;

use serde_json::json;

use crate::editors;
use crate::session::{self, AppError, AppResult};
use crate::state::{Core, CoreState, blocking};

/// The diagram with one of the model's charts, by name; the main chart if `chart` is left out.
/// A chart named here is the one the assistant's chart turns are about.
#[tauri::command]
pub(crate) async fn flow_read(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
) -> AppResult<editors::flow::FlowView> {
    let core = core.inner().clone();
    blocking(move || {
        let v = editors::flow::read_with(
            &*core.sessions()?,
            id,
            chart.as_deref(),
            Some(&core.proposals),
        )?;
        if chart.is_some() {
            core.shown_charts
                .lock()
                .unwrap()
                .insert(id, v.chart.name.clone());
        }
        Ok(v)
    })
    .await
}

/// The model's charts.
#[tauri::command]
pub(crate) async fn flow_charts(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Vec<logos_project::flow::charts::Chart>> {
    let core = core.inner().clone();
    blocking(move || editors::flow::list(&*core.sessions()?, id)).await
}

/// Adds a chart beside the model's others: blank, or a copy of the chart `copy`.
#[tauri::command]
pub(crate) async fn flow_chart_new(
    core: CoreState<'_>,
    id: u64,
    name: String,
    copy: Option<String>,
) -> AppResult<logos_project::flow::charts::Chart> {
    let core = core.inner().clone();
    blocking(move || editors::flow::create(&*core.sessions()?, id, &name, copy.as_deref())).await
}

#[tauri::command]
pub(crate) async fn flow_chart_rename(
    core: CoreState<'_>,
    id: u64,
    chart: String,
    name: String,
) -> AppResult<logos_project::flow::charts::Chart> {
    let core = core.inner().clone();
    blocking(move || {
        let c =
            editors::flow::rename_chart(&*core.sessions()?, id, &chart, &name, &core.proposals)?;
        let mut shown = core.shown_charts.lock().unwrap();
        if shown
            .get(&id)
            .is_some_and(|s| s.eq_ignore_ascii_case(&chart))
        {
            shown.insert(id, c.name.clone());
        }
        Ok(c)
    })
    .await
}

#[tauri::command]
pub(crate) async fn flow_chart_delete(
    core: CoreState<'_>,
    id: u64,
    chart: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        editors::flow::delete_chart(&*core.sessions()?, id, &chart, &core.proposals)?;
        let mut shown = core.shown_charts.lock().unwrap();
        if shown
            .get(&id)
            .is_some_and(|s| s.eq_ignore_ascii_case(&chart))
        {
            shown.remove(&id);
        }
        Ok(())
    })
    .await
}

/// Makes a chart the model's main chart, the one Build code builds from; returns the charts.
#[tauri::command]
pub(crate) async fn flow_chart_main(
    core: CoreState<'_>,
    id: u64,
    chart: String,
) -> AppResult<Vec<logos_project::flow::charts::Chart>> {
    let core = core.inner().clone();
    blocking(move || editors::flow::make_main(&*core.sessions()?, id, &chart)).await
}

/// The chart edits waiting for the user on a chart.
#[tauri::command]
pub(crate) async fn flow_proposals(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
) -> AppResult<Option<editors::flow::ProposalsView>> {
    let core = core.inner().clone();
    blocking(move || {
        editors::flow::proposals(&*core.sessions()?, id, chart.as_deref(), &core.proposals)
    })
    .await
}

/// Approves and dismisses proposed chart edits; an approval is one step in the chart's Undo
/// history, so the file as it was comes back.
#[tauri::command]
pub(crate) async fn flow_proposals_decide(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    approve: Vec<u64>,
    dismiss: Vec<u64>,
) -> AppResult<editors::flow::DecideView> {
    let core = core.inner().clone();
    blocking(move || decide_chart_edits(&core, id, chart.as_deref(), &approve, &dismiss)).await
}

pub(crate) fn decide_chart_edits(
    core: &Core,
    id: u64,
    chart: Option<&str>,
    approve: &[u64],
    dismiss: &[u64],
) -> AppResult<editors::flow::DecideView> {
    let defaults = core
        .settings
        .lock()
        .unwrap()
        .chart_defaults()
        .unwrap_or_default();
    let sessions = core.sessions()?;
    let (_, c) = editors::flow::chart_of(&sessions, id, chart)?;
    let v = editors::flow::decide(
        &sessions,
        id,
        Some(&c.name),
        &core.proposals,
        approve,
        dismiss,
        defaults,
    )?;
    (core.emit)("flow-proposals", json!({ "id": id, "chart": c.name }));
    Ok(v)
}

#[tauri::command]
pub(crate) async fn flow_change(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    changes: Vec<editors::flow::BlockChange>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || editors::flow::change(&*core.sessions()?, id, chart.as_deref(), &changes))
        .await
}

#[tauri::command]
pub(crate) async fn flow_reset_layout(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || editors::flow::reset_layout(&*core.sessions()?, id, chart.as_deref())).await
}

#[tauri::command]
pub(crate) async fn flow_preview(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    additions: Vec<logos_project::flow::Addition>,
) -> AppResult<editors::flow::GenerateView> {
    let core = core.inner().clone();
    blocking(move || editors::flow::preview(&*core.sessions()?, id, chart.as_deref(), &additions))
        .await
}

#[tauri::command]
pub(crate) async fn flow_apply(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    additions: Vec<logos_project::flow::Addition>,
) -> AppResult<Vec<String>> {
    let core = core.inner().clone();
    blocking(move || editors::flow::apply(&*core.sessions()?, id, chart.as_deref(), &additions))
        .await
}

#[tauri::command]
pub(crate) async fn flow_remove_preview(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    block: String,
) -> AppResult<editors::flow::RemoveView> {
    let core = core.inner().clone();
    blocking(move || {
        editors::flow::remove_preview(&*core.sessions()?, id, chart.as_deref(), &block)
    })
    .await
}

#[tauri::command]
pub(crate) async fn flow_remove_apply(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    block: String,
) -> AppResult<Vec<String>> {
    let core = core.inner().clone();
    blocking(move || editors::flow::remove_apply(&*core.sessions()?, id, chart.as_deref(), &block))
        .await
}

/// The concept chart's steps drafted from what go does, as edits for the Flowchart to make.
#[tauri::command]
pub(crate) async fn flow_draft(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
) -> AppResult<Vec<logos_project::flow::concept::ConceptEdit>> {
    let core = core.inner().clone();
    blocking(move || editors::flow::draft(&*core.sessions()?, id, chart.as_deref())).await
}

/// What Link to the code would link on the Flowchart, without changing anything.
#[tauri::command]
pub(crate) async fn flow_link_preview(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
) -> AppResult<Vec<logos_project::flow::build::Link>> {
    let core = core.inner().clone();
    blocking(move || editors::flow::link_preview(&*core.sessions()?, id, chart.as_deref())).await
}

/// What the Info tab names: its media type, and an image as a `data:` address
/// ([`infomedia`]); a video's bytes come from `info_video`.
#[tauri::command]
pub(crate) async fn info_media(
    core: CoreState<'_>,
    id: u64,
    src: String,
) -> AppResult<editors::infomedia::Shown> {
    let core = core.inner().clone();
    blocking(move || {
        let sessions = core.sessions()?;
        let s = sessions.get(id)?;
        let dir = s.path.parent().unwrap_or(std::path::Path::new("."));
        let media = editors::infomedia::read(&s.nlogox(), dir, &src).map_err(AppError::new)?;
        Ok(editors::infomedia::shown(&media))
    })
    .await
}

/// A video the Info tab names, as its bytes, which the page plays from a `blob:` address.
#[tauri::command]
pub(crate) async fn info_video(
    core: CoreState<'_>,
    id: u64,
    src: String,
) -> AppResult<tauri::ipc::Response> {
    let core = core.inner().clone();
    blocking(move || {
        let sessions = core.sessions()?;
        let s = sessions.get(id)?;
        let dir = s.path.parent().unwrap_or(std::path::Path::new("."));
        let media = editors::infomedia::read(&s.nlogox(), dir, &src).map_err(AppError::new)?;
        Ok(tauri::ipc::Response::new(media.bytes))
    })
    .await
}

/// Saves a file pasted into the Info tab beside the model and returns its `file:` address
/// ([`editors::infomedia::save_pasted`]). The body is the file's bytes; the headers name the model
/// (`logos-model`) and the file (`logos-name`, URI-encoded).
#[tauri::command]
pub(crate) async fn info_paste(
    core: CoreState<'_>,
    request: tauri::ipc::Request<'_>,
) -> AppResult<String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(AppError::new("the pasted file's bytes are missing"));
    };
    let header = |n: &str| {
        request
            .headers()
            .get(n)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let id: u64 = header("logos-model")
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| AppError::new("which model the file is for is missing"))?;
    let name = header("logos-name").unwrap_or_default();
    let name = percent_encoding_decode(&name);
    let bytes = bytes.clone();
    let core = core.inner().clone();
    blocking(move || {
        let sessions = core.sessions()?;
        let s = sessions.get(id)?;
        editors::infomedia::save_pasted(&s.path, &name, &bytes).map_err(AppError::new)
    })
    .await
}

/// `encodeURIComponent`'s escapes, decoded.
fn percent_encoding_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match (
            b[i],
            b.get(i + 1).copied().and_then(hex),
            b.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Opens a file a `file:` link in the Info tab names, with the system's program for it.
#[tauri::command]
pub(crate) async fn info_open(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    id: u64,
    src: String,
) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let core = core.inner().clone();
    let path = blocking(move || {
        let sessions = core.sessions()?;
        let s = sessions.get(id)?;
        let dir = s.path.parent().unwrap_or(std::path::Path::new("."));
        editors::infomedia::file_of(dir, &src).map_err(AppError::new)
    })
    .await?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::new(e.to_string()))
}

/// Renames a variable or procedure everywhere, from its block on the Flowchart.
#[tauri::command]
pub(crate) async fn flow_rename_code(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    block: String,
    name: String,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || {
        editors::flow::rename_in_code(
            &*core.sessions()?,
            id,
            chart.as_deref(),
            &block,
            &name,
            &|ext| core.language_table(ext),
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn flow_build_preview(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
) -> AppResult<editors::flow::BuildView> {
    let core = core.inner().clone();
    blocking(move || editors::flow::build_preview(&*core.sessions()?, id, chart.as_deref())).await
}

#[tauri::command]
pub(crate) async fn flow_build_apply(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
) -> AppResult<Vec<String>> {
    let core = core.inner().clone();
    blocking(move || editors::flow::build_apply(&*core.sessions()?, id, chart.as_deref())).await
}

#[tauri::command]
pub(crate) async fn flow_plan(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    blocks: Vec<logos_project::flow::PlannedBlock>,
    edges: Vec<logos_project::flow::PlannedEdge>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || editors::flow::plan(&*core.sessions()?, id, chart.as_deref(), &blocks, &edges))
        .await
}

#[tauri::command]
pub(crate) async fn flow_unplan(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    blocks: Vec<String>,
    edges: Vec<logos_project::flow::PlannedEdge>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        editors::flow::unplan(&*core.sessions()?, id, chart.as_deref(), &blocks, &edges)
    })
    .await
}

/// Edits the concept chart; returns the diagram file as it was, for Undo.
#[tauri::command]
pub(crate) async fn flow_concept(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    edits: Vec<logos_project::flow::ConceptEdit>,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || {
        editors::flow::concept(
            &*core.sessions()?,
            id,
            chart.as_deref(),
            &edits,
            &core.proposals,
        )
    })
    .await
}

/// Puts back a diagram file returned by `flow_concept` or by an earlier restore; returns the
/// file as it was, for Redo.
#[tauri::command]
pub(crate) async fn flow_restore(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    text: String,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || editors::flow::restore(&*core.sessions()?, id, chart.as_deref(), &text)).await
}

#[tauri::command]
pub(crate) async fn flow_rename(
    core: CoreState<'_>,
    id: u64,
    from: String,
    to: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || editors::flow::rename(&*core.sessions()?, id, &from, &to)).await
}

/// Starts or stops watching the flow. `reporters` are read at every
/// observation for the blocks' values.
#[tauri::command]
pub(crate) async fn flow_watch(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
    on: bool,
    reporters: Vec<String>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let sessions = core.sessions()?;
        let watch = if on {
            let diagram = editors::flow::read_with(&sessions, id, chart.as_deref(), None)?.diagram;
            Some(flow_watch_for(&core, &sessions, id, &diagram, reporters)?)
        } else {
            None
        };
        sessions.watch_flow(id, watch)
    })
    .await
}

/// What watching a model's flow needs: NetLogo's primitives for its extensions, and its entry
/// procedures from the diagram.
pub(crate) fn flow_watch_for(
    core: &Core,
    sessions: &session::Sessions,
    id: u64,
    diagram: &logos_project::flow::Diagram,
    reporters: Vec<String>,
) -> AppResult<session::FlowWatch> {
    let extensions = sessions.extensions_of(id)?;
    let language = core.language_table(&extensions).ok_or_else(|| {
        AppError::new(
            "Watching the flow needs NetLogo's primitives for the model's extensions, \
             which aren't loaded yet.",
        )
    })?;
    let entries: Vec<String> = diagram
        .blocks
        .iter()
        .filter(|b| b.entry.is_some())
        .map(|b| b.id.trim_start_matches("proc:").to_owned())
        .collect();
    Ok(session::FlowWatch {
        language,
        entries,
        reporters,
    })
}

#[tauri::command]
pub(crate) async fn flow_reporters(
    core: CoreState<'_>,
    id: u64,
    reporters: Vec<String>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.set_flow_reporters(id, reporters)).await
}

/// Writes the Flowchart exported as SVG or PNG to the file chosen in the save dialog.
#[tauri::command]
pub(crate) fn flow_export(
    path: PathBuf,
    svg: Option<String>,
    png: Option<String>,
    pdf: Option<String>,
) -> AppResult<()> {
    editors::flow::export(&path, svg.as_deref(), png.as_deref(), pdf.as_deref())
}

#[tauri::command]
pub(crate) async fn flow_forget_missing(
    core: CoreState<'_>,
    id: u64,
    chart: Option<String>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || editors::flow::forget_missing(&*core.sessions()?, id, chart.as_deref())).await
}
