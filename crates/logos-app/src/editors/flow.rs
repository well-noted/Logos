//! Model flowcharts in the app: the diagram of an open model, read from
//! its code as edited, and the layout the user gives it, kept in `<model>.flow.json`. The
//! reading is `logos_project::flow`. A model can have more charts beside the first
//! (`logos_project::flow::charts`); each command takes the one it acts on by name, the main
//! chart when it is left out, and Build code builds from the main chart only.

use std::path::{Path, PathBuf};

use logos_capabilities::proposals::ProposalStore;
use logos_nlogox::Nlogox;
use logos_project::flow::charts::{self, Chart};
use logos_project::flow::proposal::{self, Proposal};
use logos_project::flow::{
    self, Addition, ConceptEdit, Diagram, FlowFile, PlannedBlock, PlannedEdge, SavedBlock,
};
use serde::{Deserialize, Serialize};

pub use logos_capabilities::flow::BuildView;

use crate::session::{AppError, AppResult, Sessions};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowView {
    pub diagram: Diagram,
    /// The chart read.
    pub chart: Chart,
    /// Every chart of the model, the first first.
    pub charts: Vec<Chart>,
    /// The main chart's time unit, when the chart read is another chart: a tick of the model,
    /// which the run's end counts in ("120 months"), while the chart's own unit names its step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tick_unit: Option<String>,
    /// The diagram file's path, whether or not it exists yet.
    pub file: String,
    pub file_exists: bool,
    /// Why the diagram file couldn't be read; the diagram is then laid out from scratch and
    /// saving is refused, so the file isn't overwritten.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// `__includes` files that couldn't be read.
    pub unread_includes: Vec<String>,
    /// Chart edits waiting for the user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposals: Option<ProposalsView>,
    /// The diagram with the waiting edits made, other than the chart's settings and Lay out
    /// again, which the canvas shows in a bar: what the canvas draws, translucent where it
    /// differs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposed: Option<Diagram>,
}

/// The chart edits waiting for the user, and who proposed them.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalsView {
    /// "the assistant (\"chat title\")", or a client's name.
    pub by: String,
    pub items: Vec<Proposal>,
}

/// The chart edits waiting for a model's chart, after dropping those the user's own edits made
/// impossible.
pub fn proposals(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    store: &ProposalStore,
) -> AppResult<Option<ProposalsView>> {
    let (model, c) = chart_of(sessions, id, chart)?;
    if let Ok(f) = read_file(&c.path(&model)) {
        store.prune(&model, &c.file, &f.unwrap_or_default());
    }
    Ok(store
        .waiting(&model, &c.file)
        .map(|(_, by, items)| ProposalsView { by, items }))
}

/// A change to how one block is shown. Fields left out stay as they are.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockChange {
    pub id: String,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    #[serde(default)]
    pub hidden: Option<bool>,
    /// An empty note removes it.
    #[serde(default)]
    pub note: Option<String>,
}

fn read_file(path: &Path) -> Result<Option<FlowFile>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => FlowFile::parse(&text)
            .map(Some)
            .map_err(|e| format!("{} can't be read: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{} can't be read: {e}", path.display())),
    }
}

/// After Save As from `old` to `new`, the diagram files go along with the model, replacing the
/// ones `new` had: the charts, positions and plans are the model's, and they would otherwise
/// come back empty under the new name. A model with no
/// diagram file leaves `new`'s first chart alone.
pub fn follow_save_as(old: &Path, new: &Path) -> AppResult<()> {
    let failed = |e: String| AppError::new(format!("Saved the model, but {e}"));
    charts::copy_others(old, new).map_err(failed)?;
    let (from, to) = (flow::file_for(old), flow::file_for(new));
    if from == to || !from.is_file() {
        return Ok(());
    }
    std::fs::copy(&from, &to).map(|_| ()).map_err(|e| {
        AppError::new(format!(
            "Saved the model, but its flowchart wasn't copied to {}: {e}",
            to.display()
        ))
    })
}

/// The model's path and the chart named `chart`, or its main chart.
pub fn chart_of(sessions: &Sessions, id: u64, chart: Option<&str>) -> AppResult<(PathBuf, Chart)> {
    let model = sessions.get(id)?.path.clone();
    let c = charts::find(&model, chart).map_err(AppError::new)?;
    Ok((model, c))
}

fn flow_path(sessions: &Sessions, id: u64, chart: Option<&str>) -> AppResult<PathBuf> {
    let (model, c) = chart_of(sessions, id, chart)?;
    Ok(c.path(&model))
}

// ---- the model's charts --------------------------------------------------------------------

/// The charts of an open model.
pub fn list(sessions: &Sessions, id: u64) -> AppResult<Vec<Chart>> {
    Ok(charts::list(&sessions.get(id)?.path))
}

/// Adds a chart named `name`, blank or a copy of the chart `copy`.
pub fn create(sessions: &Sessions, id: u64, name: &str, copy: Option<&str>) -> AppResult<Chart> {
    let model = sessions.get(id)?.path.clone();
    let copy = copy
        .map(|c| charts::find(&model, Some(c)))
        .transpose()
        .map_err(AppError::new)?;
    charts::create(&model, name, copy.as_ref()).map_err(AppError::new)
}

/// Renames a chart; the edits proposed for it go along.
pub fn rename_chart(
    sessions: &Sessions,
    id: u64,
    chart: &str,
    name: &str,
    store: &ProposalStore,
) -> AppResult<Chart> {
    let (model, c) = chart_of(sessions, id, Some(chart))?;
    let renamed = charts::rename(&model, &c, name).map_err(AppError::new)?;
    store.rename_chart(&model, &c.file, &renamed.file);
    Ok(renamed)
}

/// Deletes a chart other than the first. Refused while edits proposed for it wait, so they
/// aren't lost without the user deciding on them.
pub fn delete_chart(
    sessions: &Sessions,
    id: u64,
    chart: &str,
    store: &ProposalStore,
) -> AppResult<()> {
    let (model, c) = chart_of(sessions, id, Some(chart))?;
    if store.waiting(&model, &c.file).is_some() {
        return Err(AppError::new(format!(
            "Edits proposed for \"{}\" are waiting; approve or dismiss them first.",
            c.name
        )));
    }
    charts::delete(&model, &c).map_err(AppError::new)?;
    store.close_chart(&model, &c.file);
    Ok(())
}

/// Makes a chart the model's main chart, the one Build code builds from.
pub fn make_main(sessions: &Sessions, id: u64, chart: &str) -> AppResult<Vec<Chart>> {
    let (model, c) = chart_of(sessions, id, Some(chart))?;
    charts::make_main(&model, &c).map_err(AppError::new)?;
    Ok(charts::list(&model))
}

/// The "process overview and scheduling" text of ODD for the model at `path` (its text
/// `model_text`, with its included files read from beside it), as "ODD from the model" drafts
/// it; `None` when no button or experiment runs code other than setup.
pub fn odd_schedule(path: &Path, model_text: &str) -> Option<String> {
    let model = Nlogox::parse(model_text).ok()?;
    let gathered = logos_project::odd_draft::gather(path, &model);
    logos_project::odd_draft::process_schedule(&model, &gathered)
}

/// The diagram of an open model with the chart named `chart` (the main chart if `None`), with
/// the chart edits waiting for it in `store`.
pub fn read_with(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    store: Option<&ProposalStore>,
) -> AppResult<FlowView> {
    let (_, c) = chart_of(sessions, id, chart)?;
    let s = sessions.get(id)?;
    let model = s.nlogox();
    let code = model.code().unwrap_or_default();
    let structure = logos_syntax::structure_of([code.as_str()]);
    let dir = s.path.parent().unwrap_or(Path::new("."));
    let mut includes = Vec::new();
    let mut unread_includes = Vec::new();
    for inc in &structure.includes {
        match std::fs::read_to_string(dir.join(inc)) {
            Ok(text) => includes.push((inc.clone(), text)),
            Err(_) => unread_includes.push(inc.clone()),
        }
    }
    let path = c.path(&s.path);
    let (saved, problem) = match read_file(&path) {
        Ok(f) => (f, None),
        Err(e) => (None, Some(e)),
    };
    let extras = logos_capabilities::flow::extras(&s.path, &model);
    let waiting = match (store, &problem) {
        (Some(store), None) => {
            let f = saved.clone().unwrap_or_default();
            store.prune(&s.path, &c.file, &f);
            store
                .waiting(&s.path, &c.file)
                .map(|(_, by, items)| (ProposalsView { by, items }, f))
        }
        _ => None,
    };
    // A behavior paradigm's row is named from its settings beside the model.
    let settings =
        std::fs::read_to_string(dir.join(flow::behavior::settings_file(&structure.includes))).ok();
    let diagram = |f: Option<&flow::FlowFile>| {
        let mut d = flow::diagram_with(&model, &includes, f, &extras);
        if let Some(s) = &settings {
            flow::behavior::name(&mut d, s);
        }
        d
    };
    let proposed = waiting.as_ref().map(|(v, f)| {
        let (g, _) = proposal::apply(f, &v.items, false);
        diagram(Some(&g))
    });
    let main_file = (!c.main).then(|| charts::main(&s.path).path(&s.path));
    let tick_unit = main_file
        .and_then(|p| read_file(&p).ok().flatten())
        .and_then(|f| f.chart)
        .map(|settings| settings.time_unit);
    Ok(FlowView {
        diagram: diagram(saved.as_ref()),
        charts: charts::list(&s.path),
        tick_unit,
        chart: c,
        file: path.to_string_lossy().into_owned(),
        file_exists: path.is_file(),
        problem,
        unread_includes,
        proposals: waiting.map(|(v, _)| v),
        proposed,
    })
}

/// What approving or dismissing proposals did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecideView {
    /// The diagram file as it was, for Undo, when approved edits changed it.
    pub before: Option<String>,
    pub approved: Vec<String>,
    pub dismissed: Vec<String>,
}

/// Approves the proposals `approve` (with what they need) and dismisses `dismiss` (with what
/// needs them). The approved edits are made to the diagram file as one step; a chart without
/// settings gets `defaults` with them.
#[allow(clippy::too_many_arguments)]
pub fn decide(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    store: &ProposalStore,
    approve: &[u64],
    dismiss: &[u64],
    defaults: flow::concept::ChartSettings,
) -> AppResult<DecideView> {
    let (model, c) = chart_of(sessions, id, chart)?;
    let path = c.path(&model);
    let before = file_text(&path)?;
    let f = read_file(&path).map_err(AppError::new)?.unwrap_or_default();
    let d = store
        .decide(&model, &c.file, &f, approve, dismiss)
        .map_err(AppError::new)?;
    let mut written = None;
    if !d.approved.is_empty() {
        let mut file = d.file;
        if file.chart.is_none() {
            file.chart = Some(defaults);
        }
        write(&path, &file)?;
        written = Some(before);
    }
    Ok(DecideView {
        before: written,
        approved: d.approved.into_iter().map(|p| p.summary).collect(),
        dismissed: d.dismissed.into_iter().map(|p| p.summary).collect(),
    })
}

/// Applies layout changes to the diagram file and writes it.
pub fn change(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    changes: &[BlockChange],
) -> AppResult<()> {
    let path = flow_path(sessions, id, chart)?;
    let mut f = read_file(&path).map_err(AppError::new)?.unwrap_or_default();
    for c in changes {
        let b = f.blocks.entry(c.id.clone()).or_default();
        if let (Some(x), Some(y)) = (c.x, c.y) {
            b.x = Some(x);
            b.y = Some(y);
        }
        if let Some(h) = c.hidden {
            b.hidden = h;
        }
        if let Some(n) = &c.note {
            b.note = (!n.trim().is_empty()).then(|| n.clone());
        }
        if *b == SavedBlock::default() {
            f.blocks.remove(&c.id);
        }
    }
    write(&path, &f)
}

/// Forgets every saved position, so the diagram is laid out again. Hidden blocks, notes and
/// planned blocks stay; a concept chart is laid out again too.
pub fn reset_layout(sessions: &Sessions, id: u64, chart: Option<&str>) -> AppResult<()> {
    let path = flow_path(sessions, id, chart)?;
    let Some(mut f) = read_file(&path).map_err(AppError::new)? else {
        return Ok(());
    };
    f.lay_out_again();
    write(&path, &f)
}

/// Removes saved blocks that are no longer in the code.
pub fn forget_missing(sessions: &Sessions, id: u64, chart: Option<&str>) -> AppResult<()> {
    let view = read_with(sessions, id, chart, None)?;
    let path = PathBuf::from(&view.file);
    let Some(mut f) = read_file(&path).map_err(AppError::new)? else {
        return Ok(());
    };
    for m in &view.diagram.missing {
        f.blocks.remove(m);
    }
    write(&path, &f)
}

fn write(path: &Path, f: &FlowFile) -> AppResult<()> {
    std::fs::write(path, f.to_json())
        .map_err(|e| AppError::new(format!("can't write {}: {e}", path.display())))
}

// ---- adding to the model from the diagram ----------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateView {
    /// The model change, by element, as the approval cards show it.
    pub change: logos_capabilities::Change,
    pub summary: Vec<String>,
}

/// The model file with the additions (`logos_project::flow::add_with`).
fn with_additions(
    model: &Nlogox,
    diagram: &Diagram,
    additions: &[Addition],
) -> Result<(Nlogox, Vec<String>), String> {
    let code = model.code().map_err(|e| e.to_string())?;
    let mut n = model.clone();
    let summary = flow::add_with(&mut n, &code, diagram, additions)?;
    Ok((n, summary))
}

fn diagram_of(sessions: &Sessions, id: u64, chart: Option<&str>) -> AppResult<Diagram> {
    Ok(read_with(sessions, id, chart, None)?.diagram)
}

/// What the additions would change, without changing anything.
pub fn preview(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    additions: &[Addition],
) -> AppResult<GenerateView> {
    let s = sessions.get(id)?;
    let model = s.nlogox();
    let d = diagram_of(sessions, id, chart)?;
    let (n, summary) = with_additions(&model, &d, additions).map_err(AppError::new)?;
    Ok(GenerateView {
        change: logos_capabilities::Change::between(
            &s.path,
            summary.join("; "),
            model.text(),
            n.text(),
        ),
        summary,
    })
}

/// Adds the code and widgets as one edit, so one undo takes all of it back. The diagram file
/// isn't written: the new blocks are bound by their names, so they come and go with the code.
pub fn apply(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    additions: &[Addition],
) -> AppResult<Vec<String>> {
    let d = diagram_of(sessions, id, chart)?;
    let mut lines = Vec::new();
    sessions.edit_as(id, "user", &mut |n| {
        let (new, summary) = with_additions(n, &d, additions)?;
        *n = new;
        lines = summary.clone();
        Ok(summary.join("; "))
    })?;
    Ok(lines)
}

// ---- removing a block's code -----------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveView {
    /// The model change, by element, as the approval cards show it.
    pub change: logos_capabilities::Change,
    pub summary: Vec<String>,
    /// What still uses the block, which the Code tab will show as problems.
    pub still_used: Vec<String>,
}

/// What removing block `block`'s code would change, without changing anything.
pub fn remove_preview(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    block: &str,
) -> AppResult<RemoveView> {
    let s = sessions.get(id)?;
    let model = s.nlogox();
    let d = diagram_of(sessions, id, chart)?;
    let code = model.code().map_err(|e| AppError::new(e.to_string()))?;
    let mut n = model.clone();
    let r = flow::remove::remove_code(&mut n, &code, &d, block).map_err(AppError::new)?;
    Ok(RemoveView {
        change: logos_capabilities::Change::between(
            &s.path,
            r.summary.join("; "),
            model.text(),
            n.text(),
        ),
        summary: r.summary,
        still_used: r.still_used,
    })
}

/// Removes block `block`'s code as one edit, so one undo puts it back.
pub fn remove_apply(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    block: &str,
) -> AppResult<Vec<String>> {
    let d = diagram_of(sessions, id, chart)?;
    let mut lines = Vec::new();
    sessions.edit_as(id, "user", &mut |n| {
        let code = n.code().map_err(|e| e.to_string())?;
        let r = flow::remove::remove_code(n, &code, &d, block)?;
        lines = r.summary.clone();
        Ok(r.summary.join("; "))
    })?;
    Ok(lines)
}

// ---- renaming a block's name in the code ----------------

/// Renames block `block` (a variable or procedure of the model's code) to `name` everywhere it
/// is used, as F2 does in the Code tab: in the code, and in the widgets and experiments, as one
/// edit that one undo takes back. `language` gives NetLogo's primitive table, which the
/// rename needs to know what each name in the code refers to. Returns the edit's summary.
pub fn rename_in_code(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    block: &str,
    name: &str,
    language: &dyn Fn(&[String]) -> Option<std::sync::Arc<logos_syntax::Language>>,
) -> AppResult<String> {
    let s = sessions.get(id)?;
    let d = diagram_of(sessions, id, chart)?;
    let b = d
        .blocks
        .iter()
        .find(|b| b.id == block)
        .ok_or_else(|| AppError::new(format!("{block} is not in the diagram")))?;
    let loc = b
        .location
        .clone()
        .ok_or_else(|| AppError::new(format!("{} isn't defined in the code.", b.name)))?;
    if let Some(file) = &loc.file {
        return Err(AppError::new(format!(
            "{} is defined in {file}; rename it in that file's tab.",
            b.name
        )));
    }
    let renamed = renamed_model(
        &s.path,
        s.nlogox().text(),
        loc.start,
        &b.name,
        name,
        language,
    )
    .map_err(AppError::new)?;
    let summary = format!("Renamed {} to {name}", b.name);
    sessions.edit_as(id, "user", &mut |m| {
        *m = renamed.clone();
        Ok(summary.clone())
    })?;
    Ok(summary)
}

/// The model file `text` (at `path`) with the name `old`, defined at `offset` in its code,
/// renamed to `name` in the code, the widgets and the experiments.
fn renamed_model(
    path: &Path,
    text: &str,
    offset: usize,
    old: &str,
    name: &str,
    language: &dyn Fn(&[String]) -> Option<std::sync::Arc<logos_syntax::Language>>,
) -> Result<Nlogox, String> {
    use logos_lsp::program::{FileKey, Program, normalize};
    let root = FileKey::Path(normalize(path));
    let program = Program::build(
        root.clone(),
        &|k| {
            if *k == root {
                Some(text.to_owned())
            } else {
                std::fs::read_to_string(k.path()?).ok()
            }
        },
        language,
    );
    let a = &program.analysis;
    let locs = a
        .rename(0, offset, name)
        .map_err(|e| format!("{old} can't be renamed: {e}."))?;
    if locs.iter().any(|l| l.source != 0) {
        return Err(format!(
            "{old} is also used in an included file; rename it in the Code tab (F2), which changes those files too."
        ));
    }
    let outside = a
        .key_at(0, offset)
        .map(|k| program.uses_outside_code(&k))
        .unwrap_or_default();
    // The widgets and experiments first, in the whole file; then the code, which replaces the
    // code section as a whole.
    let mut file = text.to_owned();
    for r in outside.iter().rev() {
        file.replace_range(r.clone(), name);
    }
    let mut code = program.members[0].view.code.clone();
    let mut ranges: Vec<_> = locs.iter().map(|l| l.range.clone()).collect();
    ranges.sort_by_key(|r| r.start);
    ranges.dedup();
    for r in ranges.iter().rev() {
        code.replace_range(r.clone(), name);
    }
    let mut renamed = Nlogox::parse(file).map_err(|e| e.to_string())?;
    renamed.set_code(&code).map_err(|e| e.to_string())?;
    Ok(renamed)
}

// ---- linking a concept chart to the code it has ---------

/// What Link to the code would link: each concept block not yet bound and the block of the code
/// with its name (`logos_project::flow::build::links`). Changes nothing; the app makes the
/// links as one chart edit.
pub fn link_preview(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
) -> AppResult<Vec<flow::build::Link>> {
    let path = flow_path(sessions, id, chart)?;
    let f = read_file(&path).map_err(AppError::new)?.unwrap_or_default();
    let d = diagram_of(sessions, id, chart)?;
    Ok(flow::build::links(&f, &d))
}

/// The concept chart's steps drafted again from what go does (`flow::draft`), as chart edits for
/// the Flowchart to make as one change; the chart file and the code don't change here.
pub fn draft(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
) -> AppResult<Vec<flow::concept::ConceptEdit>> {
    let path = flow_path(sessions, id, chart)?;
    let f = read_file(&path).map_err(AppError::new)?.unwrap_or_default();
    let d = diagram_of(sessions, id, chart)?;
    let code = sessions.get(id)?.nlogox().code().unwrap_or_default();
    Ok(flow::draft::draft(&f, &d, &code, true))
}

// ---- building code from a concept chart ------------------------------------------

/// Refuses a chart other than the main one: Build code builds from the main chart only.
fn main_only(sessions: &Sessions, id: u64, chart: Option<&str>) -> AppResult<()> {
    logos_capabilities::flow::main_only(&sessions.get(id)?.path, chart, "Build code")
        .map_err(|e| AppError::new(e.message))
}

/// What Build code would change, without changing anything. It builds from the main chart.
pub fn build_preview(sessions: &Sessions, id: u64, chart: Option<&str>) -> AppResult<BuildView> {
    main_only(sessions, id, chart)?;
    let s = sessions.get(id)?;
    let model = s.nlogox();
    logos_capabilities::flow::build_preview(&s.path, model.text())
        .map_err(|e| AppError::new(e.message))
}

/// Builds the code as one model edit (`logos_capabilities::flow::build_into`, as `flow.build`
/// does), so one undo takes all of it back, and keeps the bindings and the drawer's widgets in
/// the diagram file.
pub fn build_apply(sessions: &Sessions, id: u64, chart: Option<&str>) -> AppResult<Vec<String>> {
    main_only(sessions, id, chart)?;
    let path = sessions.get(id)?.path.clone();
    let v = logos_capabilities::flow::build_into(&path, &mut |edit| {
        let mut failed: Option<logos_capabilities::CallError> = None;
        let r = sessions.edit_as(id, "user", &mut |m| {
            edit(m).map_err(|e| {
                let msg = e.message.clone();
                failed = Some(e);
                msg
            })
        });
        match (r, failed) {
            (Ok(texts), _) => Ok(texts),
            (Err(_), Some(e)) => Err(e),
            (Err(e), None) => Err(logos_capabilities::CallError::failed(e.message)),
        }
    })
    .map_err(|e| AppError::new(e.message))?;
    Ok(v.summary)
}

/// Adds planned blocks and edges to the diagram file. A planned block's id is the id its code
/// will give it, so writing the code binds it.
pub fn plan(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    blocks: &[PlannedBlock],
    edges: &[PlannedEdge],
) -> AppResult<()> {
    let path = flow_path(sessions, id, chart)?;
    let mut f = read_file(&path).map_err(AppError::new)?.unwrap_or_default();
    for b in blocks {
        f.planned.retain(|p| p.id != b.id);
        f.planned.push(b.clone());
    }
    for e in edges {
        if !f.planned_edges.contains(e) {
            f.planned_edges.push(e.clone());
        }
    }
    write(&path, &f)
}

/// Removes planned blocks (with their planned edges) and planned edges.
pub fn unplan(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    blocks: &[String],
    edges: &[PlannedEdge],
) -> AppResult<()> {
    let path = flow_path(sessions, id, chart)?;
    let Some(mut f) = read_file(&path).map_err(AppError::new)? else {
        return Ok(());
    };
    f.planned.retain(|p| !blocks.contains(&p.id));
    f.planned_edges
        .retain(|e| !edges.contains(e) && !blocks.contains(&e.from) && !blocks.contains(&e.to));
    write(&path, &f)
}

/// The diagram file's text, or an empty string when there is none.
fn file_text(path: &Path) -> AppResult<String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(AppError::new(format!(
            "{} can't be read: {e}",
            path.display()
        ))),
    }
}

/// Applies concept chart edits (`logos_project::flow::concept`), all or none, and returns the
/// diagram file as it was before, for Undo. A new block can't take the id of a proposed one.
pub fn concept(
    sessions: &Sessions,
    id: u64,
    chart: Option<&str>,
    edits: &[ConceptEdit],
    store: &ProposalStore,
) -> AppResult<String> {
    let (model, c) = chart_of(sessions, id, chart)?;
    if let Some((_, _, waiting)) = store.waiting(&model, &c.file) {
        let proposed: Vec<&str> = waiting
            .iter()
            .filter_map(|p| match &p.edit {
                ConceptEdit::Add { block } => Some(block.id.as_str()),
                _ => None,
            })
            .collect();
        if let Some(e) = edits.iter().find_map(|e| match e {
            ConceptEdit::Add { block } if proposed.contains(&block.id.as_str()) => Some(block),
            _ => None,
        }) {
            return Err(AppError::new(format!(
                "{} is the id of a proposed block; read the chart again",
                e.id
            )));
        }
    }
    let path = c.path(&model);
    let before = file_text(&path)?;
    let mut f = read_file(&path).map_err(AppError::new)?.unwrap_or_default();
    f.edit_concepts(edits).map_err(AppError::new)?;
    write(&path, &f)?;
    Ok(before)
}

/// Puts back an earlier diagram file (from [`concept`] or another restore); an empty text
/// removes the file. The chart's name and whether it is the main chart stay as they are now:
/// Undo takes back chart edits, not those. Returns the file as it was, for Redo.
pub fn restore(sessions: &Sessions, id: u64, chart: Option<&str>, text: &str) -> AppResult<String> {
    let (model, c) = chart_of(sessions, id, chart)?;
    restore_at(&c.path(&model), c.first, text)
}

/// [`restore`] for the chart file at `path`; `first` for the model's first chart.
fn restore_at(path: &Path, first: bool, text: &str) -> AppResult<String> {
    let before = file_text(path)?;
    let now = read_file(path).ok().flatten().unwrap_or_default();
    if text.is_empty() {
        // The chart had no file: a blank chart, with its name and main mark. The first chart's
        // file goes away when nothing needs it.
        let blank = FlowFile {
            title: now.title,
            main: now.main,
            ..FlowFile::default()
        };
        if first && blank == FlowFile::default() {
            if path.is_file() {
                std::fs::remove_file(path)
                    .map_err(|e| AppError::new(format!("can't remove {}: {e}", path.display())))?;
            }
        } else {
            write(path, &blank)?;
        }
    } else {
        let back = FlowFile::parse(text).map_err(AppError::new)?;
        if back.title == now.title && back.main == now.main {
            std::fs::write(path, text)
                .map_err(|e| AppError::new(format!("can't write {}: {e}", path.display())))?;
        } else {
            write(
                path,
                &FlowFile {
                    title: now.title,
                    main: now.main,
                    ..back
                },
            )?;
        }
    }
    Ok(before)
}

/// Moves what the diagram files keep for a block to its new id after a rename in the code, in
/// every chart of the model. An agent type takes its variables along.
pub fn rename(sessions: &Sessions, id: u64, from: &str, to: &str) -> AppResult<()> {
    let model = sessions.get(id)?.path.clone();
    for c in charts::list(&model) {
        rename_in(&c.path(&model), from, to)?;
    }
    Ok(())
}

fn rename_in(path: &Path, from: &str, to: &str) -> AppResult<()> {
    let Some(mut f) = read_file(path).map_err(AppError::new)? else {
        return Ok(());
    };
    let swap = |key: &str| -> Option<String> {
        if key == from {
            return Some(to.to_owned());
        }
        // `agent:SHEEP` → `agent:FLOCK` moves `var:SHEEP:*` to `var:FLOCK:*`.
        let (Some(a), Some(b)) = (from.strip_prefix("agent:"), to.strip_prefix("agent:")) else {
            return None;
        };
        key.strip_prefix(&format!("var:{a}:"))
            .map(|rest| format!("var:{b}:{rest}"))
    };
    let blocks = std::mem::take(&mut f.blocks);
    for (k, v) in blocks {
        f.blocks.insert(swap(&k).unwrap_or(k), v);
    }
    for e in &mut f.planned_edges {
        if let Some(n) = swap(&e.from) {
            e.from = n;
        }
        if let Some(n) = swap(&e.to) {
            e.to = n;
        }
    }
    for p in &mut f.planned {
        if p.owner.as_deref() == Some(from) {
            p.owner = Some(to.to_owned());
        }
        // A concept block stays bound to its code under the new name.
        if let Some(n) = p.code.as_deref().and_then(swap) {
            p.code = Some(n);
        }
    }
    write(path, &f)
}

/// Writes an exported diagram: SVG text, or PNG or PDF bytes sent as base64.
pub fn export(
    path: &Path,
    svg: Option<&str>,
    png_base64: Option<&str>,
    pdf_base64: Option<&str>,
) -> AppResult<()> {
    let bytes = match (svg, png_base64, pdf_base64) {
        (Some(t), None, None) => t.as_bytes().to_vec(),
        (None, Some(b), None) | (None, None, Some(b)) => {
            decode_base64(b).ok_or_else(|| AppError::new("not base64"))?
        }
        _ => return Err(AppError::new("give one of SVG text, PNG data or PDF data")),
    };
    std::fs::write(path, bytes)
        .map_err(|e| AppError::new(format!("can't write {}: {e}", path.display())))
}

/// Standard base64, with or without padding; `None` for anything else.
fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let clean: Vec<u8> = text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= value(c)? << (18 - 6 * i);
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        match chunk.len() {
            4 => out.extend_from_slice(&bytes),
            3 => out.extend_from_slice(&bytes[..2]),
            2 => out.push(bytes[0]),
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_as_the_webview_sends_it() {
        assert_eq!(decode_base64("TWFu").unwrap(), b"Man");
        assert_eq!(decode_base64("TWE=").unwrap(), b"Ma");
        assert_eq!(decode_base64("TQ==").unwrap(), b"M");
        assert_eq!(decode_base64("iVBORw0KGgo=").unwrap(), b"\x89PNG\r\n\x1a\n");
        assert!(decode_base64("T$==").is_none());
    }

    #[test]
    fn a_variable_is_renamed_in_the_code_and_the_widgets() {
        let code = "globals [ harvest ]\n\nto setup\n  set harvest 0\nend\n\nto go\n  set harvest harvest + 1\nend\n";
        let text = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <monitor x=\"1\" y=\"1\" height=\"9\" width=\"9\" precision=\"17\" fontSize=\"11\" display=\"Harvest\">harvest</monitor>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
        );
        let language = |_: &[String]| Some(logos_syntax::builtin::language());
        let at = code.find("harvest").unwrap();
        let m = renamed_model(
            Path::new("Farm.nlogox"),
            &text,
            at,
            "harvest",
            "yield",
            &language,
        )
        .unwrap();
        let new = m.code().unwrap();
        assert_eq!(new, code.replace("harvest", "yield"));
        // The monitor's reporter, not its label.
        assert!(m.text().contains(">yield</monitor>"), "{}", m.text());
        assert!(m.text().contains("display=\"Harvest\""));
        // A name that is taken, or not a NetLogo name, is refused and changes nothing.
        assert!(
            renamed_model(
                Path::new("Farm.nlogox"),
                &text,
                at,
                "harvest",
                "setup",
                &language
            )
            .is_err()
        );
        assert!(
            renamed_model(
                Path::new("Farm.nlogox"),
                &text,
                at,
                "harvest",
                "two words",
                &language
            )
            .is_err()
        );
    }

    #[test]
    fn save_as_takes_the_flowchart_along() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (
            dir.path().join("Blank.nlogox"),
            dir.path().join("Mine.nlogox"),
        );
        let chart = "{\"format\": \"logos-flow\", \"version\": 2}\n";
        std::fs::write(flow::file_for(&old), chart).unwrap();
        std::fs::write(dir.path().join("Blank.annual.flow.json"), chart).unwrap();
        // The new name's own diagram file, if it had one, is replaced.
        std::fs::write(flow::file_for(&new), "{}").unwrap();
        follow_save_as(&old, &new).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Mine.flow.json")).unwrap(),
            chart
        );
        // The other charts go along too.
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Mine.annual.flow.json")).unwrap(),
            chart
        );
        // The old one stays, with the old model.
        assert!(flow::file_for(&old).is_file());
        // A model with no diagram file leaves the other's alone.
        let other = dir.path().join("Other.nlogox");
        std::fs::write(flow::file_for(&other), "kept").unwrap();
        follow_save_as(&dir.path().join("None.nlogox"), &other).unwrap();
        assert_eq!(
            std::fs::read_to_string(flow::file_for(&other)).unwrap(),
            "kept"
        );
    }

    #[test]
    fn undo_keeps_a_charts_name_and_main_mark() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("M.flow.json");
        let older = FlowFile::default().to_json();
        // Renamed and made main after the edit Undo takes back: both stay.
        let now = FlowFile {
            title: Some("monthly".into()),
            main: true,
            ..FlowFile::default()
        };
        std::fs::write(&path, now.to_json()).unwrap();
        restore_at(&path, true, &older).unwrap();
        let f = FlowFile::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(f.title.as_deref(), Some("monthly"));
        assert!(f.main);
        // Back to no file: the first chart keeps a file only for its name.
        restore_at(&path, true, "").unwrap();
        assert!(path.is_file());
        std::fs::write(&path, FlowFile::default().to_json()).unwrap();
        restore_at(&path, true, "").unwrap();
        assert!(!path.exists());
        // Another chart's file is the chart, so it stays, blank.
        let other = dir.path().join("M.annual.flow.json");
        std::fs::write(&other, now.to_json()).unwrap();
        restore_at(&other, false, "").unwrap();
        assert!(other.is_file());
        // A text that already says the same is written as it was.
        std::fs::write(&path, now.to_json()).unwrap();
        let same = FlowFile {
            title: Some("monthly".into()),
            main: true,
            ..FlowFile::default()
        }
        .to_json();
        restore_at(&path, true, &same).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), same);
    }
}
