//! The model's folder and project: what is on disk around an open model.
//!
//! `project` reads and writes `logos.toml` and the project's secrets; `data` and `dataadd` show
//! and add the project's data files; `folderview` lists the folder for the Files pane; `git`
//! drives the Git panel. Each model keeps one undo `history` and an autosaved copy
//! (`recovery`) while it has unsaved edits; `savecopy` carries a model's files along on Save As.
//! `library` reads NetLogo's Models Library and Logos's own examples.

pub(crate) mod data;
pub(crate) mod dataadd;
pub(crate) mod folderview;
pub(crate) mod git;
pub(crate) mod history;
pub(crate) mod library;
pub(crate) mod project;
pub(crate) mod recovery;
pub(crate) mod savecopy;
