//! File > Export as web page and Export series as web page: the open model (unsaved edits
//! included), or it and other model files with a picker, as one HTML file that runs in a
//! browser with nothing installed (`logos-export`), each with the walkthrough beside it if the
//! user wants (`logos_export::find_walkthrough`). The page's template comes with the app's own
//! files (`app/dist/web`, built with the front end, and only once the web engine is built); a
//! build without it uses the template beside the program or a folder LOGOS_WEB_TEMPLATE names.

use std::path::{Path, PathBuf};

use logos_bridge_client::resource_dirs_near;
use logos_export::{
    Template, find_walkthrough, model_from_text, page, read_model, read_walkthrough,
};
use serde::Serialize;

use crate::session::{AppError, AppResult};
use crate::state::{CoreState, blocking};

/// What was written.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedPage {
    pub path: PathBuf,
    pub megabytes: f64,
    pub titles: Vec<String>,
    /// What a model names that couldn't be read, left out of the page.
    pub left_out: Vec<String>,
}

/// The page template: the app's own files, else where [`Template::installed`] looks. The
/// resolver gives `index.html` for a file the app doesn't have; the template refuses it.
fn template(app: &tauri::AppHandle) -> AppResult<Template> {
    let resolver = app.asset_resolver();
    let own = Template::from_files(|name| {
        resolver
            .get(format!("web/{name}"))
            .map(|a| a.bytes().to_vec())
    });
    if let Ok(t) = own {
        return Ok(t);
    }
    let exe = std::env::current_exe().unwrap_or_default();
    Template::installed(&resource_dirs_near(&exe)).map_err(AppError::new)
}

/// The title a series takes from the page's file name: words for the dashes and underscores.
fn series_title(out: &Path) -> String {
    logos_export::title_of(out)
}

/// The models of an export: the open model, then the others, each once.
fn paths(open: &Path, others: &[PathBuf]) -> Vec<PathBuf> {
    std::iter::once(open.to_path_buf())
        .chain(others.iter().filter(|p| p.as_path() != open).cloned())
        .collect()
}

/// The walkthroughs an export would carry: each model's, found beside it, as their files' names
/// (none for a model without one), for the question whether to carry them.
#[tauri::command]
pub async fn export_page_walkthroughs(
    core: CoreState<'_>,
    id: u64,
    others: Vec<PathBuf>,
) -> AppResult<Vec<Option<String>>> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?.get(id)?;
        Ok(paths(&s.path, &others)
            .iter()
            .map(|p| {
                find_walkthrough(p)
                    .and_then(|w| w.file_name().map(|n| n.to_string_lossy().into_owned()))
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn export_page(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    id: u64,
    others: Vec<PathBuf>,
    out: PathBuf,
    series: bool,
    walkthroughs: bool,
) -> AppResult<ExportedPage> {
    let core = core.inner().clone();
    blocking(move || {
        let template = template(&app)?;
        let s = core.sessions()?.get(id)?;
        let mut left_out = Vec::new();
        let (first, missing) =
            model_from_text(&s.path, s.nlogox().text().to_owned(), None).map_err(AppError::new)?;
        left_out.extend(missing.into_iter().map(|m| format!("{}: {m}", first.name)));
        let mut models = vec![first];
        for path in others.iter().filter(|p| **p != s.path) {
            let (m, missing) = read_model(path, None).map_err(AppError::new)?;
            left_out.extend(missing.into_iter().map(|x| format!("{}: {x}", m.name)));
            models.push(m);
        }
        if walkthroughs {
            for (m, path) in models.iter_mut().zip(paths(&s.path, &others)) {
                let Some(w) = find_walkthrough(&path) else {
                    continue;
                };
                let (walk, missing) = read_walkthrough(&w).map_err(AppError::new)?;
                left_out.extend(missing.into_iter().map(|x| format!("{}: {x}", walk.name)));
                m.walkthrough = Some(walk);
            }
        }
        let title = if series || models.len() > 1 {
            series_title(&out)
        } else {
            models[0].title.clone()
        };
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let html =
            page(&template, &models, &title, series, &today, "Logos").map_err(AppError::new)?;
        std::fs::write(&out, &html)
            .map_err(|e| AppError::new(format!("{}: {e}", out.display())))?;
        Ok(ExportedPage {
            path: out,
            megabytes: html.len() as f64 / 1e6,
            titles: models.into_iter().map(|m| m.title).collect(),
            left_out,
        })
    })
    .await
}
