//! Open `.ipynb` notebooks in the app:
//! per-notebook undo history, live updates when an agent edits or runs a cell through the
//! capability layer, "Open in notebook" from experiment results, and R
//! detection and installation.

pub(crate) mod nbexport;
pub(crate) mod notebooklist;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use logos_capabilities::notebook::{
    AnalysisItem, NotebookCell, NotebookView, analysis_catalog, analysis_cells,
    empty_notebook_json, execute_notebook, find_rscript, generate_results_cells_with_meta,
    install_r_and_irkernel, load_cell, mutate_notebook_json, new_cell_json, new_cell_with,
    parse_notebook_view, restart_kernel,
};
use logos_capabilities::{CallError, Change};
use logos_experiment::results::ResultsDir;
use logos_project::{FileEntry, PROJECT_FILE, Project, Role};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::session::{AppError, AppResult, Emit};
use crate::workspace::history::History;

#[derive(Default)]
pub struct Notebooks {
    docs: Mutex<HashMap<PathBuf, NotebookDoc>>,
}

struct NotebookDoc {
    text: String,
    history: History,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotebookState {
    pub view: NotebookView,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_actor: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NotebookOp {
    AddCell {
        cell_type: String,
        source: String,
        index: Option<usize>,
    },
    SetCell {
        index: usize,
        source: String,
    },
    MoveCell {
        from: usize,
        to: usize,
    },
    DeleteCell {
        index: usize,
    },
    SetKernel {
        kernel: String,
    },
}

fn norm(p: &Path) -> PathBuf {
    logos_lsp::program::normalize(p)
}

fn rel_display(project_dir: &Path, full: &Path) -> String {
    full.strip_prefix(project_dir)
        .unwrap_or(full)
        .to_string_lossy()
        .replace('\\', "/")
}

impl Notebooks {
    pub fn text(&self, path: &Path) -> Option<String> {
        let key = norm(path);
        if let Some(d) = self.docs.lock().unwrap().get(&key) {
            return Some(d.text.clone());
        }
        std::fs::read_to_string(path).ok()
    }

    pub fn open(&self, project_dir: &Path, rel_or_full: &str) -> AppResult<NotebookState> {
        let full = norm(&project_dir.join(rel_or_full));
        let rel = rel_display(project_dir, &full);
        let mut map = self.docs.lock().unwrap();
        let doc = match map.get(&full) {
            Some(d) => d,
            None => {
                let text = std::fs::read_to_string(&full).unwrap_or_else(|_| {
                    let initial = serde_json::to_string_pretty(&empty_notebook_json("python"))
                        .unwrap_or_default();
                    let _ = crate::settings::write_atomically(&full, initial.as_bytes());
                    initial
                });
                map.insert(
                    full.clone(),
                    NotebookDoc {
                        text,
                        history: History::default(),
                    },
                );
                map.get(&full).unwrap()
            }
        };
        state_of(&rel, doc)
    }

    /// Applies an edit to a notebook, recording an undo step for `actor`, saving to disk, and
    /// notifying the front end (`notebook-edited`) so an open Notebook tab updates immediately.
    pub fn edit_as(
        &self,
        full_path: &Path,
        project_dir: &Path,
        actor: &str,
        emit: &Emit,
        edit: logos_capabilities::host::NotebookEdit<'_>,
    ) -> Result<(Change, NotebookState), CallError> {
        let full = norm(full_path);
        let rel = rel_display(project_dir, &full);
        let mut map = self.docs.lock().unwrap();
        if !map.contains_key(&full) {
            let disk = std::fs::read_to_string(&full).unwrap_or_else(|_| {
                serde_json::to_string_pretty(&empty_notebook_json("python")).unwrap_or_default()
            });
            map.insert(
                full.clone(),
                NotebookDoc {
                    text: disk,
                    history: History::default(),
                },
            );
        }
        let doc = map.get_mut(&full).unwrap();
        let before = doc.text.clone();
        let (summary, after) = edit(&before)?;
        if after != before {
            crate::settings::write_atomically(&full, after.as_bytes())
                .map_err(|e| CallError::failed(format!("cannot write {}: {e}", full.display())))?;
            doc.history.record_by(before.clone(), actor);
            doc.text = after.clone();
        }
        let change = Change::between(&full, summary.clone(), &before, &after);
        let st = state_of(&rel, doc).map_err(|e| CallError::failed(e.message))?;
        emit(
            "notebook-edited",
            json!({ "path": rel, "actor": actor, "summary": summary, "state": st }),
        );
        Ok((change, st))
    }

    pub fn apply_op(
        &self,
        project_dir: &Path,
        rel_or_full: &str,
        op: NotebookOp,
        emit: &Emit,
    ) -> AppResult<NotebookState> {
        let full = norm(&project_dir.join(rel_or_full));
        let (_, st) = self
            .edit_as(&full, project_dir, "user", emit, &mut |before| match &op {
                NotebookOp::AddCell {
                    cell_type,
                    source,
                    index,
                } => mutate_notebook_json(before, |cells| {
                    let c = new_cell_json(cell_type, source, cells.len() + 1);
                    match index {
                        Some(i) if *i <= cells.len() => cells.insert(*i, c),
                        _ => cells.push(c),
                    }
                    Ok(format!("Added {cell_type} cell"))
                }),
                NotebookOp::SetCell { index, source } => mutate_notebook_json(before, |cells| {
                    let c = cells
                        .get_mut(*index)
                        .ok_or_else(|| CallError::not_found(format!("no cell {index}")))?;
                    if let Some(o) = c.as_object_mut() {
                        let lines: Vec<&str> = if source.is_empty() {
                            Vec::new()
                        } else {
                            source.split_inclusive('\n').collect()
                        };
                        o.insert("source".into(), json!(lines));
                    }
                    Ok(format!("Edited cell {index}"))
                }),
                NotebookOp::MoveCell { from, to } => mutate_notebook_json(before, |cells| {
                    if *from >= cells.len() || *to >= cells.len() {
                        return Err(CallError::not_found("cell index out of range"));
                    }
                    let item = cells.remove(*from);
                    cells.insert(*to, item);
                    Ok(format!("Moved cell {from} to {to}"))
                }),
                NotebookOp::DeleteCell { index } => mutate_notebook_json(before, |cells| {
                    if *index >= cells.len() {
                        return Err(CallError::not_found(format!("no cell {index}")));
                    }
                    cells.remove(*index);
                    Ok(format!("Deleted cell {index}"))
                }),
                NotebookOp::SetKernel { kernel } => {
                    let mut root: Value = serde_json::from_str(before)
                        .map_err(|e| CallError::failed(e.to_string()))?;
                    let (name, display, lang) = if kernel.eq_ignore_ascii_case("r") {
                        ("ir", "R", "R")
                    } else {
                        ("python3", "Python 3", "python")
                    };
                    root["metadata"]["kernelspec"] = json!({
                        "display_name": display,
                        "language": lang,
                        "name": name,
                    });
                    root["metadata"]["language_info"] = json!({ "name": lang });
                    let after = serde_json::to_string_pretty(&root)
                        .map_err(|e| CallError::failed(e.to_string()))?;
                    restart_kernel(&full);
                    Ok((format!("Switched kernel to {display}"), after))
                }
            })
            .map_err(|e| AppError::new(e.message))?;
        Ok(st)
    }

    pub fn undo_redo(
        &self,
        project_dir: &Path,
        rel_or_full: &str,
        redo: bool,
        emit: &Emit,
    ) -> AppResult<NotebookState> {
        let full = norm(&project_dir.join(rel_or_full));
        let rel = rel_display(project_dir, &full);
        let mut map = self.docs.lock().unwrap();
        let doc = map
            .get_mut(&full)
            .ok_or_else(|| AppError::new("That notebook isn't open."))?;
        let current = doc.text.clone();
        let next = if redo {
            doc.history.redo(current)
        } else {
            doc.history.undo(current)
        };
        if let Some(text) = next {
            crate::settings::write_atomically(&full, text.as_bytes())
                .map_err(|e| AppError::new(e.to_string()))?;
            doc.text = text;
        }
        let st = state_of(&rel, doc)?;
        emit(
            "notebook-edited",
            json!({ "path": rel, "actor": "user", "summary": "Undo", "state": st }),
        );
        Ok(st)
    }

    pub fn run(
        &self,
        full_path: &Path,
        project_dir: &Path,
        index: Option<usize>,
        actor: &str,
        emit: &Emit,
    ) -> Result<(Vec<NotebookCell>, NotebookState), CallError> {
        let full = norm(full_path);
        let rel = rel_display(project_dir, &full);
        let before = self
            .text(&full)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", full.display())))?;
        let conn_dir =
            logos_api::connection::folder().and_then(|d| d.parent().map(Path::to_path_buf));
        let (after, ran_cells) =
            execute_notebook(&full, project_dir, &before, index, conn_dir.as_deref())?;
        let mut map = self.docs.lock().unwrap();
        let doc = map.entry(full.clone()).or_insert_with(|| NotebookDoc {
            text: before.clone(),
            history: History::default(),
        });
        if after != before {
            crate::settings::write_atomically(&full, after.as_bytes())
                .map_err(|e| CallError::failed(format!("cannot write {}: {e}", full.display())))?;
            doc.text = after;
        }
        let st = state_of(&rel, doc).map_err(|e| CallError::failed(e.message))?;
        emit(
            "notebook-edited",
            json!({ "path": rel, "actor": actor, "summary": "Ran notebook cell", "state": st }),
        );
        Ok((ran_cells, st))
    }

    /// Creates a new notebook or appends cells to an existing one for `results_dir`.
    pub fn export_results(
        &self,
        model_path: &Path,
        results_dir: &Path,
        notebook_path: &Path,
        append: bool,
        kernel: &str,
        emit: &Emit,
    ) -> AppResult<NotebookState> {
        let project_dir = model_path
            .parent()
            .ok_or_else(|| AppError::new("the model has no folder"))?;
        let rdir = ResultsDir::open(results_dir).map_err(|e| AppError::new(e.to_string()))?;
        let exp_name = &rdir.meta.experiment;
        let settings = crate::experiments::SettingsFile::load(model_path).get(exp_name);
        let rel_results = rel_display(project_dir, results_dir);
        let cells_to_add = generate_results_cells_with_meta(
            exp_name,
            &rel_results,
            kernel,
            &settings.analysis,
            Some(&settings.design),
            &rdir.meta.metrics,
            &rdir.meta.variables,
        );
        let full_nb = norm(notebook_path);
        let base_json = if append && full_nb.is_file() {
            std::fs::read_to_string(&full_nb).map_err(|e| AppError::new(e.to_string()))?
        } else {
            serde_json::to_string_pretty(&empty_notebook_json(kernel))
                .map_err(|e| AppError::new(e.to_string()))?
        };
        // Runs made for an assignment say first where they deviated from it.
        let assignment = logos_experiment::classroom::AssignmentRecord::read(results_dir);
        let (_, updated_json) = mutate_notebook_json(&base_json, |cells| {
            if let Some(a) = &assignment {
                let lines = a.lines();
                let mut text = format!("**{}**\n", lines[0]);
                for l in &lines[1..] {
                    text.push_str(&format!("\n- {l}"));
                }
                cells.push(new_cell_json("markdown", &text, cells.len() + 1));
            }
            for (kind, src, meta) in &cells_to_add {
                // The data and analysis cells say what they are, so they fold and can be
                // changed like cells added in the notebook.
                let c = if meta.is_null() {
                    new_cell_json(kind, src, cells.len() + 1)
                } else {
                    new_cell_with(kind, src, meta.clone())
                };
                cells.push(c);
            }
            Ok(format!("Added analysis cells for {exp_name}"))
        })
        .map_err(|e| AppError::new(e.message))?;

        if let Some(parent) = full_nb.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        crate::settings::write_atomically(&full_nb, updated_json.as_bytes())
            .map_err(|e| AppError::new(e.to_string()))?;

        // Register in `logos.toml` if the folder is a project and the notebook is inside it.
        if project_dir.join(PROJECT_FILE).is_file()
            && let Ok(rel) = full_nb.strip_prefix(norm(project_dir))
            && let Ok(mut proj) = Project::open(project_dir)
        {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if proj
                .files()
                .is_ok_and(|fs| !fs.iter().any(|f| f.path == rel_str))
            {
                let mut entry = FileEntry::new(&rel_str, Role::Code);
                entry.language = Some(if kernel.eq_ignore_ascii_case("r") {
                    "r".into()
                } else {
                    "python".into()
                });
                let _ = proj.set_file(&entry);
                let _ = proj.save();
            }
        }

        let rel_nb = rel_display(project_dir, &full_nb);
        {
            let mut map = self.docs.lock().unwrap();
            map.insert(
                full_nb.clone(),
                NotebookDoc {
                    text: updated_json,
                    history: History::default(),
                },
            );
        }
        let st = self.open(project_dir, &rel_nb)?;
        emit(
            "notebook-edited",
            json!({ "path": rel_nb, "actor": "user", "summary": "Opened results in notebook", "state": st }),
        );
        Ok(st)
    }

    /// Inserts an analysis at `index` (the end when `None`) as one undo step: a heading, and the
    /// code cell that draws it, which records the analysis in its metadata so it can be changed
    /// later. When the notebook doesn't read results yet and `data` names a results folder, its
    /// data cell goes first.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_analysis(
        &self,
        project_dir: &Path,
        rel_or_full: &str,
        item: &AnalysisItem,
        index: Option<usize>,
        data: Option<(&str, bool)>,
        context: &AnalysisContext,
        emit: &Emit,
    ) -> AppResult<NotebookState> {
        let item = &with_schedule(item, context);
        let full = norm(&project_dir.join(rel_or_full));
        let current = self.open(project_dir, rel_or_full)?;
        let kernel = current.view.kernel.clone();
        let has_data = current.view.cells.iter().any(|c| {
            c.data.is_some()
                || (c.cell_type == "code"
                    && (c.source.contains("df =") || c.source.contains("df <-")))
        });
        let title = analysis_catalog()
            .templates
            .into_iter()
            .find(|t| t.kind == item.kind)
            .map(|t| t.title)
            .unwrap_or_else(|| item.kind.replace('_', " "));
        let mut new_cells: Vec<Value> = Vec::new();
        if !has_data
            && item.kind != logos_capabilities::notebook::ODD_FROM_MODEL
            && let Some((folder, csv)) = data
        {
            new_cells.push(new_cell_with(
                "code",
                &load_cell(folder, csv, &kernel),
                json!({ "data": folder }),
            ));
        }
        new_cells.push(new_cell_json("markdown", &format!("### {title}"), 0));
        if let (logos_capabilities::notebook::ODD_FROM_MODEL, Some(elements)) =
            (item.kind.as_str(), &context.odd)
        {
            // A cell per ODD element, each marked drafted until it is checked.
            new_cells.push(new_cell_json("markdown", ODD_INTRO, 0));
            for (i, e) in elements.iter().enumerate() {
                new_cells.push(new_cell_with(
                    "markdown",
                    &crate::share::odd::cell_markdown(i, e),
                    crate::share::odd::cell_metadata(e),
                ));
            }
        } else {
            for (cell_type, src) in analysis_cells(
                item,
                &kernel,
                &context.metrics,
                &context.variables,
                context.design.as_ref(),
            ) {
                new_cells.push(if cell_type == "code" {
                    new_cell_with("code", &src, json!({ "analysis": item }))
                } else {
                    new_cell_json(&cell_type, &src, 0)
                });
            }
        }
        let (_, st) = self
            .edit_as(&full, project_dir, "user", emit, &mut |before| {
                mutate_notebook_json(before, |cells| {
                    let start = index.unwrap_or(cells.len()).min(cells.len());
                    for (pos, c) in (start..).zip(new_cells.iter()) {
                        cells.insert(pos, c.clone());
                    }
                    Ok(format!("Added {title}"))
                })
            })
            .map_err(|e| AppError::new(e.message))?;
        Ok(st)
    }

    /// Makes the analysis cell at `index` again with new bindings, keeping its place, as one undo
    /// step. Its outputs are cleared, since they belong to the old code.
    pub fn update_analysis(
        &self,
        project_dir: &Path,
        rel_or_full: &str,
        index: usize,
        item: &AnalysisItem,
        context: &AnalysisContext,
        emit: &Emit,
    ) -> AppResult<NotebookState> {
        let item = &with_schedule(item, context);
        let full = norm(&project_dir.join(rel_or_full));
        let current = self.open(project_dir, rel_or_full)?;
        let kernel = current.view.kernel.clone();
        let src = analysis_cells(
            item,
            &kernel,
            &context.metrics,
            &context.variables,
            context.design.as_ref(),
        )
        .into_iter()
        .find(|(k, _)| k == "code")
        .map(|(_, s)| s)
        .ok_or_else(|| AppError::new("That analysis has no code."))?;
        let title_of = |kind: &str| {
            analysis_catalog()
                .templates
                .into_iter()
                .find(|t| t.kind == kind)
                .map(|t| t.title)
                .unwrap_or_else(|| kind.replace('_', " "))
        };
        let old_heading = current
            .view
            .cells
            .get(index)
            .and_then(|c| c.analysis.as_ref())
            .map(|a| format!("### {}", title_of(&a.kind)));
        let new_heading = format!("### {}", title_of(&item.kind));
        let (_, st) = self
            .edit_as(&full, project_dir, "user", emit, &mut |before| {
                mutate_notebook_json(before, |cells| {
                    // The heading Logos wrote above the cell follows the analysis.
                    if index > 0
                        && let Some(old) = &old_heading
                        && let Some(h) = cells.get_mut(index - 1)
                        && h.get("cell_type").and_then(Value::as_str) == Some("markdown")
                        && join_source(h.get("source")).trim() == old
                    {
                        h["source"] = json!(new_heading);
                    }
                    let cell = cells.get_mut(index).ok_or_else(|| {
                        CallError::not_found(format!("the notebook has no cell {index}"))
                    })?;
                    let mut fresh = new_cell_with("code", &src, json!({ "analysis": item }));
                    if let Some(id) = cell.get("id").cloned() {
                        fresh["id"] = id;
                    }
                    *cell = fresh;
                    Ok(format!(
                        "Changed the {} analysis",
                        item.kind.replace('_', " ")
                    ))
                })
            })
            .map_err(|e| AppError::new(e.message))?;
        Ok(st)
    }
}

/// A cell's source as one string (Jupyter stores it as a string or a list of lines).
fn join_source(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
        _ => String::new(),
    }
}

/// The cell above the elements of "ODD from the model".
#[cfg(not(feature = "llm-and-publishing"))]
const ODD_INTRO: &str = "Drafted by Logos from the model: its code and included files, its \
     Interface, its experiments and the project's files. Every sentence is read from the model, \
     quoted from its author, or marked To write for you to write. Check each element, edit it, and mark it checked; Copy to the \
     Info tab copies the checked elements into the model's Info tab.";
/// With the `llm-and-publishing` feature the ODD is also kept as data beside the model.
#[cfg(feature = "llm-and-publishing")]
const ODD_INTRO: &str = "Drafted by Logos from the model: its code and included files, its \
     Interface, its experiments and the project's files. Every sentence is read from the model, \
     quoted from its author, or marked To write for you to write. Check each element, edit it, and mark it checked; Copy to the \
     Info tab copies the checked elements into the model's Info tab. Logos keeps the ODD beside \
     the model (`<model>.odd.json`): when the model changes, the elements not checked yet are \
     drafted again, and a checked one is kept as you wrote it and marked when what it describes \
     changed.";

/// What an analysis can bind to: an experiment's metrics and swept variables, and its design.
#[derive(Debug, Default)]
pub struct AnalysisContext {
    /// The model's process overview and scheduling (from its Flowchart), for the ODD template.
    pub schedule: Option<String>,
    pub metrics: Vec<String>,
    pub variables: Vec<String>,
    pub design: Option<logos_experiment::design::Design>,
    /// For "ODD from the model", the elements drafted from the model.
    pub odd: Option<Vec<crate::share::odd::Element>>,
}

/// For the ODD template, the item with the model's process overview and scheduling (from its
/// Flowchart), unless the item names one already.
fn with_schedule(item: &AnalysisItem, context: &AnalysisContext) -> AnalysisItem {
    let mut item = item.clone();
    if item.kind == "odd_protocol_markdown"
        && let Some(s) = &context.schedule
    {
        item.bindings
            .entry("schedule".into())
            .or_insert_with(|| s.clone());
    }
    item
}

fn state_of(rel_path: &str, doc: &NotebookDoc) -> AppResult<NotebookState> {
    let view = parse_notebook_view(rel_path, &doc.text).map_err(|e| AppError::new(e.message))?;
    Ok(NotebookState {
        view,
        can_undo: doc.history.can_undo(),
        can_redo: doc.history.can_redo(),
        undo_actor: doc.history.undo_actor().map(str::to_owned),
    })
}

pub fn r_status() -> Value {
    match find_rscript() {
        Some(p) => json!({ "installed": true, "path": p.to_string_lossy() }),
        None => json!({ "installed": false, "path": Value::Null }),
    }
}

pub fn install_r() -> AppResult<String> {
    install_r_and_irkernel().map_err(AppError::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ODD template gets the model's schedule; an item that names one keeps it, and
    /// other templates are left alone.
    #[test]
    fn odd_items_take_the_models_schedule() {
        let context = AnalysisContext {
            schedule: Some("Each run of `go`, in order:\n1. `move`\n".into()),
            metrics: Vec::new(),
            variables: Vec::new(),
            design: None,
            odd: None,
        };
        let odd = AnalysisItem {
            kind: "odd_protocol_markdown".into(),
            ..AnalysisItem::default()
        };
        assert_eq!(
            with_schedule(&odd, &context).bindings["schedule"],
            "Each run of `go`, in order:\n1. `move`\n"
        );
        let mut own = odd.clone();
        own.bindings.insert("schedule".into(), "mine".into());
        assert_eq!(with_schedule(&own, &context).bindings["schedule"], "mine");
        let other = AnalysisItem {
            kind: "line_over_ticks".into(),
            ..AnalysisItem::default()
        };
        assert!(with_schedule(&other, &context).bindings.is_empty());
    }
}
