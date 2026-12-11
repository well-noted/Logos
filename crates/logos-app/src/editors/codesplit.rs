//! Split model code in the app: proposing sections, moving procedures
//! between them, and keeping sections as `.nls` files in `__includes` instead. The text work is
//! `logos_project::split`; this module applies it to an open model and its project.

use std::path::{Component, Path, PathBuf};

use logos_project::split;
use logos_project::{CodeSplit, Project, SplitMode};
use serde::Serialize;

use crate::session::{AppError, AppResult, Sessions};

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::new(e.to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionView {
    pub name: String,
    pub lines: usize,
    pub procedures: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    /// The code with the proposed section markers.
    pub code: String,
    pub sections: Vec<SectionView>,
}

fn views(sections: &[split::Section]) -> Vec<SectionView> {
    sections
        .iter()
        .map(|s| SectionView {
            name: s.name.clone(),
            lines: s.text.lines().count(),
            procedures: split::procedures(&s.text),
        })
        .collect()
}

/// A first division of `code` into sections, for the user to look at before applying.
pub fn propose(code: &str) -> Proposal {
    let sections = split::propose(code);
    Proposal {
        code: split::join(&sections),
        sections: views(&sections),
    }
}

fn model_code(sessions: &Sessions, id: u64) -> AppResult<(PathBuf, String)> {
    let s = sessions.get(id)?;
    Ok((s.path.clone(), s.code()))
}

/// Replaces the model's code as one undoable edit.
fn set_code(sessions: &Sessions, id: u64, code: &str, summary: &str) -> AppResult<()> {
    sessions.edit_as(id, "user", &mut |n| {
        n.set_code(code).map_err(|e| e.to_string())?;
        Ok(summary.to_owned())
    })?;
    Ok(())
}

/// Records the split mode in `logos.toml`, when the model is in a project.
fn record_mode(model: &Path, split: Option<CodeSplit>) -> AppResult<()> {
    let Some(dir) = model.parent() else {
        return Ok(());
    };
    if !dir.join(logos_project::PROJECT_FILE).is_file() {
        return Ok(());
    }
    let mut p = Project::open(dir).map_err(err)?;
    if p.code_split().ok().flatten() != split {
        p.set_code_split(split.as_ref());
        p.save().map_err(err)?;
    }
    Ok(())
}

/// The split setting in `logos.toml`, if any.
pub fn mode(sessions: &Sessions, id: u64) -> AppResult<Option<(String, String)>> {
    let (path, _) = model_code(sessions, id)?;
    let Some(dir) = path.parent() else {
        return Ok(None);
    };
    if !dir.join(logos_project::PROJECT_FILE).is_file() {
        return Ok(None);
    }
    let p = Project::open(dir).map_err(err)?;
    Ok(p.code_split()
        .map_err(err)?
        .map(|s| (s.mode.as_str().to_owned(), s.folder)))
}

/// Divides the model's code into the proposed sections.
pub fn apply_proposal(sessions: &Sessions, id: u64) -> AppResult<()> {
    let (path, code) = model_code(sessions, id)?;
    let p = propose(&code);
    set_code(sessions, id, &p.code, "Divided the code into sections")?;
    record_mode(
        &path,
        Some(CodeSplit {
            mode: SplitMode::Sections,
            folder: String::new(),
        }),
    )
}

/// Moves a procedure to another section (made if needed).
pub fn move_procedure(sessions: &Sessions, id: u64, procedure: &str, to: &str) -> AppResult<()> {
    if !split::valid_name(to) {
        return Err(AppError::new(
            "A section name can have only letters, digits, -, _ and . so it can be a file name.",
        ));
    }
    let (_, code) = model_code(sessions, id)?;
    let moved = split::move_procedure(&code, procedure, to)
        .ok_or_else(|| AppError::new(format!("No procedure {procedure} in the code.")))?;
    set_code(
        sessions,
        id,
        &moved,
        &format!("Moved {procedure} to section {to}"),
    )
}

/// Joins the sections back into one piece of code, without markers.
pub fn unsplit(sessions: &Sessions, id: u64) -> AppResult<()> {
    let (path, code) = model_code(sessions, id)?;
    set_code(
        sessions,
        id,
        &split::strip_markers(&code),
        "Removed the section markers",
    )?;
    record_mode(&path, None)
}

/// A path inside the model's folder for an `.nls` file named relative to it.
pub fn nls_path(model: &Path, rel: &str) -> AppResult<PathBuf> {
    let p = Path::new(rel);
    let inside = p
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !inside || !rel.to_ascii_lowercase().ends_with(".nls") {
        return Err(AppError::new(format!(
            "{rel} isn't an .nls file in the model's folder."
        )));
    }
    Ok(model.parent().unwrap_or(Path::new(".")).join(p))
}

/// Saves the model's named sections without declarations as `<folder>/<name>.nls`, lists them in
/// `__includes`, and saves the model. Refuses to overwrite a file that is there already with
/// other text.
pub fn to_files(sessions: &Sessions, id: u64, folder: &str) -> AppResult<Vec<String>> {
    let s = sessions.get(id)?;
    if s.is_dirty() {
        return Err(AppError::new(
            "Save the model first: the sections become files next to the saved model.",
        ));
    }
    let (path, code) = model_code(sessions, id)?;
    let inc = split::to_includes(&split::sections(&code), folder).map_err(|problems| {
        AppError::new(
            problems
                .iter()
                .map(|p| format!("{}: {}", p.section, p.message))
                .collect::<Vec<_>>()
                .join(" "),
        )
    })?;
    if inc.files.is_empty() {
        return Err(AppError::new(
            "No section can become a file: divide the code into sections first. Sections with declarations stay in the model.",
        ));
    }
    let mut targets = Vec::new();
    for (rel, text) in &inc.files {
        let full = nls_path(&path, rel)?;
        if let Ok(old) = std::fs::read_to_string(&full)
            && old != *text
        {
            return Err(AppError::new(format!(
                "{rel} is there already with other code; rename the section or move the file first."
            )));
        }
        targets.push((full, text));
    }
    for (full, text) in &targets {
        if let Some(d) = full.parent() {
            std::fs::create_dir_all(d).map_err(err)?;
        }
        crate::settings::write_atomically(full, text.as_bytes()).map_err(err)?;
    }
    let names: Vec<String> = inc.files.iter().map(|(p, _)| p.clone()).collect();
    set_code(
        sessions,
        id,
        &inc.main,
        &format!("Moved {} sections to .nls files", names.len()),
    )?;
    sessions.save(id)?;
    record_mode(
        &path,
        Some(CodeSplit {
            mode: SplitMode::Includes,
            folder: folder.trim_matches('/').to_owned(),
        }),
    )?;
    Ok(names)
}

/// Brings `.nls` files listed in `__includes` back into the model's code as sections and saves
/// the model. The files stay on disk.
pub fn from_files(sessions: &Sessions, id: u64, files: &[String]) -> AppResult<()> {
    let s = sessions.get(id)?;
    if s.is_dirty() {
        return Err(AppError::new("Save the model first."));
    }
    let (path, code) = model_code(sessions, id)?;
    let mut read = Vec::new();
    for rel in files {
        let text = std::fs::read_to_string(nls_path(&path, rel)?)
            .map_err(|e| AppError::new(format!("Can't read {rel}: {e}")))?;
        read.push((rel.clone(), text));
    }
    let back = split::from_includes(&code, &read);
    set_code(
        sessions,
        id,
        &back,
        &format!("Brought {} .nls files back into the code", read.len()),
    )?;
    sessions.save(id)?;
    record_mode(
        &path,
        Some(CodeSplit {
            mode: SplitMode::Sections,
            folder: String::new(),
        }),
    )
}
