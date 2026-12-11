//! Notebooks: listing, opening, editing and running `.ipynb` notebooks, notebooks made from
//! results and analyses, their export, and R's detection and installation.

use std::path::{Path, PathBuf};

use serde_json::Value as Json;

use crate::editors;
use crate::experiments;
use crate::notebooks;
use crate::session::{AppError, AppResult};
use crate::settings;
#[cfg(feature = "llm-and-publishing")]
use crate::share;
use crate::state::{Core, CoreState, blocking, model_path, odd_draft};

/// `path`, or the first of `<stem> 2.<ext>`, `<stem> 3.<ext>`, ... beside it that is free.
fn free_name(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| path.with_file_name(format!("{stem} {n}{ext}")))
        .find(|p| !p.exists())
        .expect("some name is free")
}

/// Adds a calibration's result to `<experiment>-calibration.ipynb` next to the model, making the
/// notebook if needed; returns its path relative to the project.
#[tauri::command]
pub(crate) async fn notebook_from_calibration(
    core: CoreState<'_>,
    id: u64,
    experiment: String,
    folder: String,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new(".")).to_path_buf();
        let stem: String = experiment
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let rel = format!("{stem}-calibration.ipynb");
        let full = dir.join(&rel);
        if !full.is_file() {
            let text = serde_json::to_string_pretty(
                &logos_capabilities::notebook::empty_notebook_json("python"),
            )
            .map_err(|e| AppError::new(e.to_string()))?;
            settings::write_atomically(&full, text.as_bytes())
                .map_err(|e| AppError::new(e.to_string()))?;
        }
        let item = logos_capabilities::notebook::AnalysisItem {
            discipline: "Empirical Calibration (ABC)".into(),
            kind: "calibration_result".into(),
            bindings: [("folder".to_owned(), folder)].into_iter().collect(),
            ..Default::default()
        };
        core.notebooks.insert_analysis(
            &dir,
            &rel,
            &item,
            None,
            None,
            &notebooks::AnalysisContext::default(),
            &core.emit,
        )?;
        Ok(rel)
    })
    .await
}

#[tauri::command]
pub(crate) async fn notebooks_list(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Vec<notebooks::notebooklist::NotebookEntry>> {
    let core = core.inner().clone();
    blocking(move || {
        Ok(notebooks::notebooklist::list_for_model(&model_path(
            &core, id,
        )?))
    })
    .await
}

/// File > New notebook…: an empty notebook for the model; returns its path in the model's folder.
#[tauri::command]
pub(crate) async fn notebook_new(core: CoreState<'_>, id: u64, name: String) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || notebooks::notebooklist::create_for_model(&model_path(&core, id)?, &name))
        .await
}

#[tauri::command]
pub(crate) async fn notebook_open(
    core: CoreState<'_>,
    id: u64,
    path: String,
) -> AppResult<notebooks::NotebookState> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        core.notebooks.open(dir, &path)
    })
    .await
}

#[tauri::command]
pub(crate) async fn notebook_edit(
    core: CoreState<'_>,
    id: u64,
    path: String,
    op: notebooks::NotebookOp,
) -> AppResult<notebooks::NotebookState> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        core.notebooks.apply_op(dir, &path, op, &core.emit)
    })
    .await
}

#[tauri::command]
pub(crate) async fn notebook_undo(
    core: CoreState<'_>,
    id: u64,
    path: String,
    redo: bool,
) -> AppResult<notebooks::NotebookState> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        core.notebooks.undo_redo(dir, &path, redo, &core.emit)
    })
    .await
}

#[tauri::command]
pub(crate) async fn notebook_run(
    core: CoreState<'_>,
    id: u64,
    path: String,
    index: Option<usize>,
) -> AppResult<notebooks::NotebookState> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        let full = dir.join(&path);
        let (_, st) = core
            .notebooks
            .run(&full, dir, index, "user", &core.emit)
            .map_err(|e| AppError::new(e.message))?;
        Ok(st)
    })
    .await
}

#[tauri::command]
pub(crate) async fn notebook_restart(core: CoreState<'_>, id: u64, path: String) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        logos_capabilities::notebook::restart_kernel(&dir.join(&path));
        Ok(())
    })
    .await
}

/// Whether the notebook's kernel is running, so the notebook can say it is starting one.
#[tauri::command]
pub(crate) async fn notebook_kernel_running(
    core: CoreState<'_>,
    id: u64,
    path: String,
) -> AppResult<bool> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let dir = m.parent().unwrap_or(Path::new("."));
        Ok(logos_capabilities::notebook::kernel_running(
            &dir.join(&path),
        ))
    })
    .await
}

#[tauri::command]
pub(crate) async fn notebook_from_results(
    core: CoreState<'_>,
    id: u64,
    results_dir: PathBuf,
    notebook_path: PathBuf,
    append: bool,
    kernel: String,
    fresh: Option<bool>,
) -> AppResult<notebooks::NotebookState> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        // A new notebook named for the user: the name, or the first of "name 2", "name 3"...
        // that is free.
        let notebook_path = if fresh == Some(true) {
            free_name(notebook_path)
        } else {
            notebook_path
        };
        core.notebooks.export_results(
            &m,
            &results_dir,
            &notebook_path,
            append,
            &kernel,
            &core.emit,
        )
    })
    .await
}

/// The context of an analysis that reads no experiment ("ODD from the model"): the model's
/// schedule, and no metrics, variables or design.
fn model_context_of(core: &Core, id: u64) -> AppResult<(PathBuf, notebooks::AnalysisContext)> {
    let s = core.sessions()?;
    let path = s.get(id)?.path.clone();
    let text = s.text_of(&path).unwrap_or_default();
    Ok((
        path.clone(),
        notebooks::AnalysisContext {
            schedule: editors::flow::odd_schedule(&path, &text),
            metrics: Vec::new(),
            variables: Vec::new(),
            design: None,
            odd: None,
        },
    ))
}

/// An experiment's metrics, swept variables and design, for generating its analyses.
pub(crate) fn analysis_context_of(
    core: &Core,
    id: u64,
    experiment: &str,
) -> AppResult<(PathBuf, notebooks::AnalysisContext)> {
    let s = core.sessions()?;
    let path = s.get(id)?.path.clone();
    let text = s.text_of(&path).unwrap_or_default();
    let e = experiments::list(&path, &text)?
        .into_iter()
        .find(|e| e.name == experiment)
        .ok_or_else(|| AppError::new(format!("The model has no experiment {experiment}.")))?;
    let schedule = editors::flow::odd_schedule(&path, &text);
    Ok((
        path,
        notebooks::AnalysisContext {
            schedule,
            metrics: e.metrics.clone(),
            variables: e.variables.iter().map(|(n, _)| n.clone()).collect(),
            design: e
                .settings
                .design
                .is_active()
                .then(|| e.settings.design.clone()),
            odd: None,
        },
    ))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn notebook_insert_analysis(
    core: CoreState<'_>,
    id: u64,
    path: String,
    item: logos_capabilities::notebook::AnalysisItem,
    index: Option<usize>,
    experiment: String,
    results_dir: Option<PathBuf>,
) -> AppResult<notebooks::NotebookState> {
    let core = core.inner().clone();
    blocking(move || {
        let odd = item.kind == logos_capabilities::notebook::ODD_FROM_MODEL;
        // "ODD from the model" is drafted from the model alone: a model with no experiment
        // (a network model like the Alaska example) has one too.
        let (model, mut cx) = if odd && experiment.is_empty() {
            model_context_of(&core, id)?
        } else {
            analysis_context_of(&core, id, &experiment)?
        };
        if odd {
            let drafted = odd_draft(&core, id)?;
            // With the `llm-and-publishing` feature the ODD is kept as data beside the model: the cells come
            // from it, so checked text stays as written and stale elements say so.
            #[cfg(feature = "llm-and-publishing")]
            let drafted = match share::odd::sync(&model, &drafted, true).map_err(AppError::new)? {
                Some(doc) => share::odd::from_data(&doc),
                None => drafted,
            };
            cx.odd = Some(drafted);
        }
        let dir = model.parent().unwrap_or(Path::new("."));
        let folder = results_dir.map(|r| {
            r.strip_prefix(dir)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| r.to_string_lossy().replace('\\', "/"))
        });
        let csv = experiments::SettingsFile::load(&model)
            .get(&experiment)
            .analysis
            .source_format
            .eq_ignore_ascii_case("csv");
        core.notebooks.insert_analysis(
            dir,
            &path,
            &item,
            index,
            folder.as_deref().map(|f| (f, csv)),
            &cx,
            &core.emit,
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn notebook_update_analysis(
    core: CoreState<'_>,
    id: u64,
    path: String,
    index: usize,
    item: logos_capabilities::notebook::AnalysisItem,
    experiment: String,
) -> AppResult<notebooks::NotebookState> {
    let core = core.inner().clone();
    blocking(move || {
        let (model, cx) = analysis_context_of(&core, id, &experiment)?;
        let dir = model.parent().unwrap_or(Path::new("."));
        core.notebooks
            .update_analysis(dir, &path, index, &item, &cx, &core.emit)
    })
    .await
}

/// A notebook's export: writes the results as CSV and JSON and their dictionary
/// beside the notebook, and returns what the Methods section is written from.
#[tauri::command]
pub(crate) async fn notebook_export_prepare(
    core: CoreState<'_>,
    id: u64,
    path: String,
) -> AppResult<notebooks::nbexport::ExportFacts> {
    let core = core.inner().clone();
    blocking(move || {
        let model = model_path(&core, id)?;
        let dir = model.parent().unwrap_or(Path::new(".")).to_path_buf();
        notebooks::nbexport::prepare(&dir, &model, &dir.join(&path))
    })
    .await
}

/// Writes the export's HTML beside the notebook and, when asked, the RO-Crate package;
/// returns the files written.
#[tauri::command]
pub(crate) async fn notebook_export_write(
    core: CoreState<'_>,
    id: u64,
    path: String,
    html: String,
    facts: notebooks::nbexport::ExportFacts,
    ro_crate: bool,
) -> AppResult<Vec<PathBuf>> {
    let core = core.inner().clone();
    blocking(move || {
        let model = model_path(&core, id)?;
        let dir = model.parent().unwrap_or(Path::new(".")).to_path_buf();
        let notebook = dir.join(&path);
        let mut written = vec![notebooks::nbexport::write_html(&notebook, &html)?];
        if ro_crate {
            written.push(notebooks::nbexport::write_crate(
                &dir, &model, &notebook, &facts,
            )?);
        }
        Ok(written)
    })
    .await
}

#[tauri::command]
pub(crate) fn notebook_r_status() -> Json {
    notebooks::r_status()
}

#[tauri::command]
pub(crate) async fn notebook_install_r() -> AppResult<String> {
    blocking(notebooks::install_r).await
}
