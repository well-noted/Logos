//! What the plain-NetLogo libraries share: economics, fire spread, memetics, noise color,
//! QuantWealth and resilience indicators.
//!
//! Each is one `.nls` file that a model includes, with no settings to choose. A library
//! describes itself once, by implementing [`Library`], and gets the same three capabilities:
//! [`List`] (`<library>.list`) returns its catalog, [`Read`] (`<library>.read`) says whether a
//! model has the file beside it and includes it, and [`Apply`] (`<library>.apply`) adds the
//! include and writes the file. Each library keeps its own named result types (its state and
//! its apply output), because those names are part of the published API.

use std::marker::PhantomData;
use std::path::Path;

use logos_nlogox::Nlogox;
use logos_project::{FileEntry, Project, Role};
use schemars::JsonSchema;
use serde::Serialize;

use crate::behavior::{AddedFile, EmptyParams, ModelParam};
use crate::edit::Change;
use crate::{CallError, Capability, Category, Context, Entry, Preview, entry};

/// One library: its file, its catalog, and the words its three capabilities use.
pub trait Library: 'static {
    /// The file name written beside the model, such as `noise-color.nls`.
    const FILE: &'static str;
    /// The description the file gets in `logos.toml`.
    const FILE_DESCRIPTION: &'static str;

    /// The name and description of the `list` capability.
    const LIST_NAME: &'static str;
    const LIST_DESCRIPTION: &'static str;
    /// The name and description of the `read` capability.
    const READ_NAME: &'static str;
    const READ_DESCRIPTION: &'static str;
    /// The name and description of the `apply` capability, and its few-word summary.
    const APPLY_NAME: &'static str;
    const APPLY_DESCRIPTION: &'static str;
    const APPLY_SUMMARY: &'static str;

    type Catalog: Serialize + JsonSchema;
    type State: Serialize + JsonSchema + From<Presence>;
    type ApplyOutput: Serialize + JsonSchema + From<Applied>;

    /// What the `list` capability returns.
    fn catalog() -> Self::Catalog;
    /// The text of the file.
    fn nls() -> String;
}

/// Whether a model has a library's file beside it, and whether its code includes it.
pub struct Presence {
    pub present: bool,
    pub included: bool,
}

/// What applying a library did.
pub struct Applied {
    pub files: Vec<AddedFile>,
    pub change: Change,
    pub summary: String,
}

/// The library's three capabilities, in the order the API lists them.
pub(crate) fn entries<L: Library>() -> Vec<Entry> {
    vec![entry::<List<L>>(), entry::<Read<L>>(), entry::<Apply<L>>()]
}

/// Adds `__includes [ "<file>" ]` to the model's code.
pub fn include_in_code<L: Library>(code: &str) -> String {
    crate::behavior::add_nls_include(code, L::FILE)
}

/// Writes the library's file into `dir`, renaming the file's locals that clash with names in
/// the model that includes it, and registering it in `logos.toml` if the folder is a project.
pub fn write_files<L: Library>(dir: &Path) -> Result<Vec<AddedFile>, CallError> {
    let path = dir.join(L::FILE);
    let tmp = path.with_extension("logos-tmp");
    let text = crate::behavior::nls_for_folder(dir, L::FILE, L::nls());
    std::fs::write(&tmp, text)
        .and_then(|_| std::fs::rename(&tmp, &path))
        .map_err(|e| CallError::failed(format!("{}: {e}", path.display())))?;
    if dir.join(logos_project::PROJECT_FILE).is_file()
        && let Ok(mut proj) = Project::open(dir)
    {
        let mut f = FileEntry::new(L::FILE, Role::Code);
        f.language = Some("netlogo".into());
        f.description = Some(L::FILE_DESCRIPTION.into());
        let _ = proj.set_file(&f);
        let _ = proj.save();
    }
    Ok(vec![AddedFile {
        name: L::FILE.into(),
        wrote: true,
    }])
}

/// `<library>.list`: the library's catalog.
pub struct List<L>(PhantomData<L>);

impl<L: Library> Capability for List<L> {
    const NAME: &'static str = L::LIST_NAME;
    const DESCRIPTION: &'static str = L::LIST_DESCRIPTION;
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = EmptyParams;
    type Output = L::Catalog;

    fn call(_cx: &Context, _params: Self::Params) -> Result<Self::Output, CallError> {
        Ok(L::catalog())
    }
}

/// `<library>.read`: whether the model has the file beside it and includes it.
pub struct Read<L>(PhantomData<L>);

impl<L: Library> Capability for Read<L> {
    const NAME: &'static str = L::READ_NAME;
    const DESCRIPTION: &'static str = L::READ_DESCRIPTION;
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = ModelParam;
    type Output = L::State;

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let (path, n) = crate::behavior::load_model(cx, params.model.as_deref())?;
        let dir = path.parent().unwrap_or(Path::new("."));
        let code = n.code().map_err(|e| CallError::failed(e.to_string()))?;
        Ok(Presence {
            present: dir.join(L::FILE).is_file(),
            included: code.contains(&format!("\"{}\"", L::FILE)),
        }
        .into())
    }
}

/// `<library>.apply`: adds the include to the model's code, then writes the file.
pub struct Apply<L>(PhantomData<L>);

impl<L: Library> Capability for Apply<L> {
    const NAME: &'static str = L::APPLY_NAME;
    const DESCRIPTION: &'static str = L::APPLY_DESCRIPTION;
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = ModelParam;
    type Output = L::ApplyOutput;

    fn summary(_params: &Self::Params) -> String {
        L::APPLY_SUMMARY.into()
    }

    fn preview(cx: &Context, params: &Self::Params) -> Result<Preview, CallError> {
        let (path, mut n) = crate::behavior::load_model(cx, params.model.as_deref())?;
        let before = n.text().to_owned();
        let code = n.code().map_err(|e| CallError::failed(e.to_string()))?;
        n.set_code(&include_in_code::<L>(&code))
            .map_err(|e| CallError::failed(e.to_string()))?;
        let summary = Self::summary(params);
        let change = Change::between(&path, summary.clone(), &before, n.text());
        Ok(Preview {
            summary,
            change: Some(change),
        })
    }

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let (path, _) = crate::behavior::load_model(cx, params.model.as_deref())?;
        let dir = path
            .parent()
            .ok_or_else(|| CallError::failed("model path has no parent folder"))?;
        let summary = Self::summary(&params);
        let actor = cx.session.actor.label();
        let (before, after) = cx.host.edit_model(&path, &actor, &mut |n: &mut Nlogox| {
            let code = n.code().map_err(|e| CallError::failed(e.to_string()))?;
            let new = include_in_code::<L>(&code);
            if new != code {
                n.set_code(&new)
                    .map_err(|e| CallError::failed(e.to_string()))?;
            }
            Ok(summary.clone())
        })?;
        let change = Change::between(&path, summary.clone(), &before, &after);
        // The include is in the model now, so the file's locals are checked against its names.
        let files = write_files::<L>(dir)?;
        Ok(Applied {
            files,
            change,
            summary,
        }
        .into())
    }
}
