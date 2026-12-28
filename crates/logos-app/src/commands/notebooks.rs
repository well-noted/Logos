//! Notebooks: listing, opening, editing and running `.ipynb` notebooks, notebooks made from
//! results and analyses, their export, and R's detection and installation.

use std::path::{Path, PathBuf};

use serde_json::Value as Json;

use crate::editors;
use crate::experiments;
use crate::notebooks;
use crate::session::{AppError, AppResult};
use crate::settings;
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

/// The ODD cells of the notebook at `path` brought up to the model as it is now (see
/// `share::odd::refresh_cell`), with the drafts and the cells the refresh changed.
fn refresh_odd(
    core: &Core,
    id: u64,
    path: &str,
) -> AppResult<(
    notebooks::NotebookState,
    Vec<share::odd::Element>,
    Vec<usize>,
)> {
    let model = model_path(core, id)?;
    let dir = model.parent().unwrap_or(Path::new("."));
    let full = dir.join(path);
    let state = core.notebooks.open(dir, path)?;
    if state.view.cells.iter().all(|c| c.odd.is_none()) {
        return Ok((state, Vec::new(), Vec::new()));
    }
    let drafted = odd_draft(core, id)?;
    #[cfg(feature = "llm-and-publishing")]
    let doc = logos_project::odd::OddDoc::load(&model).map_err(AppError::new)?;
    #[cfg(feature = "llm-and-publishing")]
    let recorded = |element: &str| {
        doc.as_ref()
            .and_then(|d| d.element(element))
            .map(share::odd::Recorded::of)
    };
    #[cfg(not(feature = "llm-and-publishing"))]
    let recorded = |_: &str| None::<share::odd::Recorded>;
    let mut changed = Vec::new();
    let refresh = |before: &str, changed: &mut Vec<usize>| {
        logos_capabilities::notebook::mutate_notebook_json(before, |cells| {
            changed.clear();
            for (i, cell) in cells.iter_mut().enumerate() {
                let element = cell["metadata"]["logos"]["odd"].as_str().map(str::to_owned);
                let Some(element) = element else { continue };
                if let Some(now) = drafted.iter().find(|d| d.id == element)
                    && share::odd::refresh_cell(cell, now, recorded(&element).as_ref())
                {
                    changed.push(i);
                }
            }
            Ok("Marked the ODD elements the model changed".into())
        })
    };
    // Written only when a cell changed: rewriting an unchanged notebook would reformat it.
    let text = core.notebooks.text(&full).unwrap_or_default();
    refresh(&text, &mut changed).map_err(|e| AppError::new(e.message))?;
    if changed.is_empty() {
        return Ok((state, drafted, changed));
    }
    let (_, state) = core
        .notebooks
        .edit_as(&full, dir, "logos", &core.emit, &mut |before| {
            refresh(before, &mut changed)
        })
        .map_err(|e| AppError::new(e.message))?;
    Ok((state, drafted, changed))
}

/// Records in the ODD beside the model the cells of `state` that carry no mark: the
/// researcher's checked text as it is now. Marked cells are not reviewed and are left out,
/// and a checked element among them stays stale.
#[cfg(feature = "llm-and-publishing")]
fn record_checked(
    model: &Path,
    state: &notebooks::NotebookState,
    drafted: &[share::odd::Element],
    only: Option<usize>,
) -> AppResult<()> {
    let Some(mut doc) = share::odd::sync(model, drafted, true).map_err(AppError::new)? else {
        return Ok(());
    };
    let drafts = share::odd::drafts(drafted);
    for cell in &state.view.cells {
        let Some(element) = &cell.odd else { continue };
        if only.is_some_and(|i| i != cell.index) || share::odd::is_marked(&cell.source) {
            continue;
        }
        doc.check(element, &share::odd::text_of_cell(&cell.source), &drafts);
    }
    doc.save(model).map_err(AppError::new)
}

/// Brings an existing ODD notebook up to the model. With `record` (after Copy ODD to the Info
/// tab), also keeps the checked text in the ODD beside the model.
pub(crate) fn odd_refresh(
    core: &Core,
    id: u64,
    path: &str,
    record: bool,
) -> AppResult<notebooks::NotebookState> {
    let (state, drafted, _) = refresh_odd(core, id, path)?;
    #[cfg(feature = "llm-and-publishing")]
    if record && !drafted.is_empty() {
        record_checked(&model_path(core, id)?, &state, &drafted, None)?;
    }
    #[cfg(not(feature = "llm-and-publishing"))]
    let _ = (record, drafted);
    Ok(state)
}

/// Mark checked on the ODD cell at `index`. A cell the model changed under since the
/// researcher last saw it is updated instead, and not checked: the flag says which.
pub(crate) fn odd_mark_checked(
    core: &Core,
    id: u64,
    path: &str,
    index: usize,
) -> AppResult<(notebooks::NotebookState, bool)> {
    let (state, drafted, changed) = refresh_odd(core, id, path)?;
    if changed.contains(&index) {
        return Ok((state, false));
    }
    let model = model_path(core, id)?;
    let dir = model.parent().unwrap_or(Path::new("."));
    let (_, state) = core
        .notebooks
        .edit_as(&dir.join(path), dir, "user", &core.emit, &mut |before| {
            logos_capabilities::notebook::mutate_notebook_json(before, |cells| {
                let now = cells.get(index).and_then(|c| {
                    let element = c["metadata"]["logos"]["odd"].as_str()?;
                    drafted.iter().find(|d| d.id == element)
                });
                let (Some(now), Some(cell)) = (now, cells.get_mut(index)) else {
                    return Err(logos_capabilities::CallError::not_found(format!(
                        "no ODD element in cell {index}"
                    )));
                };
                share::odd::check_cell(cell, now);
                Ok("Marked an ODD element checked".into())
            })
        })
        .map_err(|e| AppError::new(e.message))?;
    #[cfg(feature = "llm-and-publishing")]
    record_checked(&model, &state, &drafted, Some(index))?;
    Ok((state, true))
}

#[tauri::command]
pub(crate) async fn notebook_odd_refresh(
    core: CoreState<'_>,
    id: u64,
    path: String,
    record: bool,
) -> AppResult<notebooks::NotebookState> {
    let core = core.inner().clone();
    blocking(move || odd_refresh(&core, id, &path, record)).await
}

#[derive(serde::Serialize)]
pub(crate) struct OddChecked {
    state: notebooks::NotebookState,
    checked: bool,
}

#[tauri::command]
pub(crate) async fn notebook_odd_check(
    core: CoreState<'_>,
    id: u64,
    path: String,
    index: usize,
) -> AppResult<OddChecked> {
    let core = core.inner().clone();
    blocking(move || {
        let (state, checked) = odd_mark_checked(&core, id, &path, index)?;
        Ok(OddChecked { state, checked })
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

#[cfg(all(test, feature = "llm-and-publishing"))]
mod odd_tests {
    use super::*;
    use logos_capabilities::notebook::new_cell_with;
    use logos_project::odd::{OddDoc, State};
    use serde_json::{Value, json};
    use std::sync::Arc;

    /// Fire opened on the native engine, with its ODD drafted into a notebook beside it as
    /// Model > ODD from the model… does.
    struct Fixture {
        core: Arc<Core>,
        dir: tempfile::TempDir,
        id: u64,
    }

    const NOTEBOOK: &str = "Fire ODD.ipynb";

    impl Fixture {
        fn new() -> Fixture {
            let dir = tempfile::tempdir().unwrap();
            let core = Arc::new(Core::new(
                dir.path().join("data"),
                Arc::new(|_: &str, _: Json| {}),
            ));
            core.settings
                .lock()
                .unwrap()
                .other
                .insert("engine".into(), json!("native"));
            core.start_engine();
            let fire = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox");
            let model = dir.path().join("Fire.nlogox");
            std::fs::copy(fire, &model).unwrap();
            let id = core.sessions().unwrap().open(&model).unwrap().id;
            let f = Fixture { core, dir, id };
            let drafted = odd_draft(&f.core, f.id).unwrap();
            let doc = share::odd::sync(&f.model(), &drafted, true)
                .unwrap()
                .unwrap();
            let mut cells: Vec<Value> = Vec::new();
            for (i, e) in share::odd::from_data(&doc).iter().enumerate() {
                cells.push(new_cell_with(
                    "markdown",
                    &share::odd::cell_markdown(i, e),
                    share::odd::cell_metadata(e),
                ));
            }
            let notebook =
                json!({ "cells": cells, "metadata": {}, "nbformat": 4, "nbformat_minor": 5 });
            std::fs::write(
                f.dir.path().join(NOTEBOOK),
                serde_json::to_string_pretty(&notebook).unwrap(),
            )
            .unwrap();
            f
        }

        fn model(&self) -> PathBuf {
            self.dir.path().join("Fire.nlogox")
        }

        fn doc(&self) -> OddDoc {
            OddDoc::load(&self.model()).unwrap().unwrap()
        }

        fn refresh(&self, record: bool) -> Vec<String> {
            let state = odd_refresh(&self.core, self.id, NOTEBOOK, record).unwrap();
            state.view.cells.into_iter().map(|c| c.source).collect()
        }

        /// A new global: the model's declarations change, which the entities element reads.
        fn change_model(&self, name: &str) {
            let code = self
                .core
                .sessions()
                .unwrap()
                .get(self.id)
                .unwrap()
                .nlogox()
                .code()
                .unwrap();
            let new = code.replacen("globals [", &format!("globals [\n  {name}"), 1);
            assert_ne!(new, code);
            self.core
                .sessions()
                .unwrap()
                .set_code(self.id, &new)
                .unwrap();
        }

        fn edit(&self, index: usize, f: impl Fn(&str) -> String) {
            let state = self.core.notebooks.open(self.dir.path(), NOTEBOOK).unwrap();
            let source = f(&state.view.cells[index].source);
            self.core
                .notebooks
                .apply_op(
                    self.dir.path(),
                    NOTEBOOK,
                    notebooks::NotebookOp::SetCell { index, source },
                    &self.core.emit,
                )
                .unwrap();
        }
    }

    // Cell 1 is Entities, the second element.
    const ENTITIES: usize = 1;

    #[test]
    fn an_existing_notebook_shows_what_changed_and_copying_checks_nothing() {
        let f = Fixture::new();
        let (_, checked) = odd_mark_checked(&f.core, f.id, NOTEBOOK, ENTITIES).unwrap();
        assert!(checked);
        f.edit(ENTITIES, |s| format!("{s}\n\nMy words on entities."));
        assert!(f.refresh(false)[ENTITIES].contains("My words"));
        f.change_model("added-since");

        let cells = f.refresh(false);
        assert!(
            cells[ENTITIES].contains(share::odd::STALE),
            "{}",
            cells[ENTITIES]
        );
        assert!(cells[ENTITIES].contains("declarations"));
        assert!(cells[ENTITIES].contains("My words on entities."));

        // Copy ODD to the Info tab records the checked text only, leaving the stale mark.
        let cells = f.refresh(true);
        assert!(cells[ENTITIES].contains(share::odd::STALE));
        let e = f.doc().element("entities").unwrap().clone();
        assert!(e.is_stale(), "{:?}", e.changed);
        let doc = f.doc();
        let checked: Vec<&str> = doc
            .elements
            .iter()
            .filter(|e| e.state == State::Checked)
            .map(|e| e.id.as_str())
            .collect();
        assert_eq!(checked, ["entities"], "copying checked nothing else");

        // Reopened: the notebook on disk carries the mark.
        let text = std::fs::read_to_string(f.dir.path().join(NOTEBOOK)).unwrap();
        assert!(text.contains("The model changed since this was checked."));

        // Mark checked again clears it, and keeps the words.
        let (state, checked) = odd_mark_checked(&f.core, f.id, NOTEBOOK, ENTITIES).unwrap();
        assert!(checked);
        let source = &state.view.cells[ENTITIES].source;
        assert!(!share::odd::is_marked(source), "{source}");
        assert!(source.contains("My words on entities."));
        let e = f.doc().element("entities").unwrap().clone();
        assert!(!e.is_stale() && e.state == State::Checked);
        assert!(e.text.contains("My words on entities."));
    }

    #[test]
    fn a_drafted_element_is_drafted_again_unless_edited_and_marking_waits_for_the_reader() {
        let f = Fixture::new();
        f.change_model("added-first");
        // The draft the researcher sees is out of date: marking it is refused, and it is
        // drafted again instead.
        let (state, checked) = odd_mark_checked(&f.core, f.id, NOTEBOOK, ENTITIES).unwrap();
        assert!(!checked);
        let source = state.view.cells[ENTITIES].source.clone();
        assert!(
            source.contains(share::odd::CHANGED) && source.contains("added-first"),
            "{source}"
        );
        assert_eq!(f.doc().element("entities").unwrap().state, State::Drafted);

        // Edited but unchecked text is kept, and only noted.
        f.edit(ENTITIES, |s| format!("{s}\n\nMy unfinished note."));
        f.change_model("added-second");
        let cells = f.refresh(false);
        assert!(
            cells[ENTITIES].contains("My unfinished note."),
            "{}",
            cells[ENTITIES]
        );
        assert!(cells[ENTITIES].contains("Your edits are kept"));
        assert!(!cells[ENTITIES].contains("added-second\n"));

        let (state, checked) = odd_mark_checked(&f.core, f.id, NOTEBOOK, ENTITIES).unwrap();
        assert!(checked);
        assert!(!share::odd::is_marked(&state.view.cells[ENTITIES].source));
        assert_eq!(f.doc().element("entities").unwrap().state, State::Checked);
    }

    #[test]
    fn a_line_removed_by_hand_is_still_compared_with_what_the_text_came_from() {
        let f = Fixture::new();
        f.edit(ENTITIES, |s| s.replace(share::odd::DRAFTED, ""));
        f.change_model("added-later");
        let cells = f.refresh(true);
        assert!(
            cells[ENTITIES].contains(share::odd::STALE),
            "{}",
            cells[ENTITIES]
        );
        assert_ne!(f.doc().element("entities").unwrap().state, State::Checked);
    }
}
