//! The notebooks that belong to a model: the Notebooks tab lists them and File > New notebook…
//! makes one. A model's notebooks are the `*.ipynb` files in its folder and in the folders
//! under it, two levels down at most (`analysis/` is the usual place), so a scan stays short
//! even in a folder with data in it.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use logos_capabilities::notebook::empty_notebook_json;
use serde::Serialize;
use serde_json::Value;

use crate::session::{AppError, AppResult};

/// How many folders deep the scan goes below the model's folder.
const MAX_DEPTH: usize = 2;
/// The most notebooks listed (a folder of thousands is not a model's analysis).
const MAX_LISTED: usize = 200;
/// A notebook bigger than this is listed without a summary line (it is not read).
const MAX_READ: u64 = 4 * 1024 * 1024;
/// Folders that never hold a model's own notebooks.
const SKIP: &[&str] = &[
    ".ipynb_checkpoints",
    "node_modules",
    "target",
    "__pycache__",
    ".git",
];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NotebookEntry {
    /// Relative to the model's folder, with `/` (what `notebook_open` takes).
    pub path: String,
    /// The file name without `.ipynb`.
    pub name: String,
    pub size: u64,
    /// Milliseconds since 1970, when the file system says.
    pub modified_ms: Option<u64>,
    /// The first line of the first markdown cell, without its `#`s; empty when there is none.
    pub summary: String,
}

/// The first line of the notebook's first markdown cell, or "".
pub fn summary_of(text: &str) -> String {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return String::new();
    };
    let Some(cells) = v.get("cells").and_then(Value::as_array) else {
        return String::new();
    };
    for c in cells {
        if c.get("cell_type").and_then(Value::as_str) != Some("markdown") {
            continue;
        }
        let src = match c.get("source") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect::<String>(),
            _ => String::new(),
        };
        if let Some(line) = src.lines().map(str::trim).find(|l| !l.is_empty()) {
            let line = line.trim_start_matches('#').trim();
            let mut out: String = line.chars().take(140).collect();
            if line.chars().count() > 140 {
                out.push('…');
            }
            return out;
        }
    }
    String::new()
}

fn scan(dir: &Path, depth: usize, base: &Path, out: &mut Vec<NotebookEntry>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        if out.len() >= MAX_LISTED {
            return;
        }
        let path = e.path();
        // `symlink_metadata` so a link to a folder is not followed (a cycle cannot hang the scan).
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let file_name = e.file_name().to_string_lossy().into_owned();
        if meta.is_dir() {
            if depth < MAX_DEPTH && !SKIP.contains(&file_name.as_str()) {
                scan(&path, depth + 1, base, out);
            }
            continue;
        }
        if !meta.is_file() || !file_name.to_lowercase().ends_with(".ipynb") {
            continue;
        }
        let summary = if meta.len() <= MAX_READ {
            std::fs::read_to_string(&path)
                .map(|t| summary_of(&t))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64);
        out.push(NotebookEntry {
            path: path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/"),
            name: file_name[..file_name.len() - ".ipynb".len()].to_owned(),
            size: meta.len(),
            modified_ms,
            summary,
        });
    }
}

/// The notebooks of the model at `model_path`, the folder's own first, then by path.
pub fn list_for_model(model_path: &Path) -> Vec<NotebookEntry> {
    let Some(dir) = model_path.parent() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    scan(dir, 0, dir, &mut out);
    out.sort_by(|a, b| {
        let depth = |p: &str| p.matches('/').count();
        depth(&a.path)
            .cmp(&depth(&b.path))
            .then_with(|| a.path.to_lowercase().cmp(&b.path.to_lowercase()))
    });
    out
}

/// A notebook name made safe for a file name, or the reason it cannot be one.
fn clean_name(name: &str) -> AppResult<String> {
    let mut n = name.trim();
    if n.to_lowercase().ends_with(".ipynb") {
        n = n[..n.len() - ".ipynb".len()].trim_end();
    }
    if n.is_empty() {
        return Err(AppError::new("Give the notebook a name."));
    }
    if n.chars()
        .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return Err(AppError::new(
            "A notebook name cannot hold any of  < > : \" / \\ | ? *",
        ));
    }
    if n.ends_with('.') {
        return Err(AppError::new("A notebook name cannot end with a dot."));
    }
    Ok(n.to_owned())
}

/// Where a new notebook goes: `analysis/` beside the model when that folder exists, else beside
/// the model.
fn target_dir(model_path: &Path) -> PathBuf {
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let analysis = dir.join("analysis");
    if analysis.is_dir() {
        analysis
    } else {
        dir.to_path_buf()
    }
}

/// Makes an empty Python notebook called `name` for the model and returns its path relative to
/// the model's folder. Never replaces a file: a name already taken is an error that says so.
pub fn create_for_model(model_path: &Path, name: &str) -> AppResult<String> {
    let name = clean_name(name)?;
    let base = model_path.parent().unwrap_or(Path::new("."));
    let dir = target_dir(model_path);
    let full = dir.join(format!("{name}.ipynb"));
    let taken = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten().any(|e| {
                e.file_name().to_string_lossy().to_lowercase()
                    == format!("{name}.ipynb").to_lowercase()
            })
        })
        .unwrap_or(false);
    if taken {
        return Err(AppError::new(format!(
            "There is already a notebook called {name}. Pick another name."
        )));
    }
    let text = serde_json::to_string_pretty(&empty_notebook_json("python")).unwrap_or_default();
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&full)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                AppError::new(format!(
                    "There is already a notebook called {name}. Pick another name."
                ))
            } else {
                AppError::new(format!(
                    "Logos could not make the notebook in {}: {e}. Check that the folder is not read-only.",
                    dir.display()
                ))
            }
        })?;
    f.write_all(text.as_bytes())
        .map_err(|e| AppError::new(format!("Logos could not write {}: {e}.", full.display())))?;
    Ok(full
        .strip_prefix(base)
        .unwrap_or(&full)
        .to_string_lossy()
        .replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("logos-nblist-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn nb(md: &str) -> String {
        serde_json::json!({"cells": [
            {"cell_type": "code", "source": ["x = 1"], "metadata": {}, "outputs": []},
            {"cell_type": "markdown", "source": [format!("{md}\n"), "more"], "metadata": {}}
        ], "metadata": {}, "nbformat": 4, "nbformat_minor": 5})
        .to_string()
    }

    #[test]
    fn summary_is_the_first_markdown_line() {
        assert_eq!(summary_of(&nb("# Hohokam analysis")), "Hohokam analysis");
        assert_eq!(summary_of("not json"), "");
        assert_eq!(summary_of(r#"{"cells":[]}"#), "");
        assert_eq!(
            summary_of(r#"{"cells":[{"cell_type":"markdown","source":"\n\n## Two\nx"}]}"#),
            "Two"
        );
    }

    #[test]
    fn lists_the_folder_and_two_levels_and_no_deeper() {
        let d = temp("list");
        let model = d.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        std::fs::write(d.join("top.ipynb"), nb("Top")).unwrap();
        std::fs::create_dir_all(d.join("analysis/data")).unwrap();
        std::fs::write(d.join("analysis/m-analysis.ipynb"), nb("# M")).unwrap();
        std::fs::write(d.join("analysis/data/deep.ipynb"), nb("Deep")).unwrap();
        std::fs::create_dir_all(d.join("analysis/data/too/far")).unwrap();
        std::fs::write(d.join("analysis/data/too/far/gone.ipynb"), nb("Far")).unwrap();
        std::fs::create_dir_all(d.join("analysis/.ipynb_checkpoints")).unwrap();
        std::fs::write(
            d.join("analysis/.ipynb_checkpoints/m-checkpoint.ipynb"),
            nb("C"),
        )
        .unwrap();
        std::fs::write(d.join("notes.txt"), "no").unwrap();
        let got = list_for_model(&model);
        let paths: Vec<_> = got.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "top.ipynb",
                "analysis/m-analysis.ipynb",
                "analysis/data/deep.ipynb"
            ]
        );
        assert_eq!(got[1].name, "m-analysis");
        assert_eq!(got[1].summary, "M");
        assert!(got[0].size > 0 && got[0].modified_ms.is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_model_without_notebooks_lists_none() {
        let d = temp("none");
        let model = d.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        assert!(list_for_model(&model).is_empty());
        assert!(list_for_model(&d.join("missing/m.nlogox")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn creates_in_analysis_when_it_exists_else_beside_the_model() {
        let d = temp("create");
        let model = d.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        assert_eq!(create_for_model(&model, "first").unwrap(), "first.ipynb");
        std::fs::create_dir_all(d.join("analysis")).unwrap();
        let p = create_for_model(&model, "second.ipynb").unwrap();
        assert_eq!(p, "analysis/second.ipynb");
        let text = std::fs::read_to_string(d.join(&p)).unwrap();
        assert!(text.contains("\"nbformat\""), "a standard notebook");
        assert_eq!(list_for_model(&model).len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_taken_name_is_refused_and_the_file_is_left_alone() {
        let d = temp("taken");
        let model = d.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        std::fs::write(d.join("mine.ipynb"), "keep me").unwrap();
        let e = create_for_model(&model, "Mine").unwrap_err();
        assert!(
            e.message.contains("already a notebook called Mine"),
            "{}",
            e.message
        );
        assert_eq!(
            std::fs::read_to_string(d.join("mine.ipynb")).unwrap(),
            "keep me"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bad_names_give_text() {
        let d = temp("bad");
        let model = d.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        for bad in ["", "   ", ".ipynb", "a/b", "a\\b", "what?", "dots."] {
            let e = create_for_model(&model, bad).unwrap_err();
            assert!(!e.message.is_empty(), "{bad}");
        }
        assert!(list_for_model(&model).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_without_write_rights_gives_text_not_a_panic() {
        let d = temp("ro");
        let model = d.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        let mut perm = std::fs::metadata(&d).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&d, perm.clone()).unwrap();
        let r = create_for_model(&model, "blocked");
        // Restore first, so the cleanup works whatever happens.
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&d, perm).unwrap();
        match r {
            // A user who may write anyway (root on a server) still gets a notebook.
            Ok(p) => assert_eq!(p, "blocked.ipynb"),
            Err(e) => assert!(
                e.message.contains("could not make the notebook"),
                "{}",
                e.message
            ),
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
