//! App-wide commands: the app's version and build features, its startup model, logging from the
//! page, closing the app, fonts, highlighting names, the models folder, and printing a page or a
//! handout as PDF.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value as Json, json};
use tauri::Manager;

use crate::experiments;
use crate::netlogo;
use crate::session::{AppError, AppResult};
use crate::state::{Core, CoreState, blocking, model_path};
use crate::workspace;

#[tauri::command]
pub(crate) fn app_info(core: CoreState) -> Json {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "dataDir": core.store.dir(),
        "platform": std::env::consts::OS,
        "netlogoVersion": netlogo::engine::NETLOGO_VERSION,
    })
}

/// The optional features this build was compiled with (`llm-and-publishing`). The front end hides
/// the entries of a feature that is not on; see `app/src/features.ts`. With them,
/// `jit-default` when the native engine compiles procedures to machine code unless a setting
/// turns it off, which is what Settings shows until one is chosen.
#[tauri::command]
pub(crate) fn build_features() -> Vec<&'static str> {
    let mut features = logos_capabilities::llm_and_publishing::build_features();
    // `real_places_import` is in this build: the data panel's Get for elevation is live.
    features.push("real-places-fetch");
    if logos_experiment::native::jit_default() {
        features.push("jit-default");
    }
    // The data panel can fetch rain (CHIRPS v2 and v3): the page's rain row is live.
    features.push("real-places-rain");
    // `rain_sources_for_place`: the data panel lists every rain source for the place and era;
    // GPCC (1891 on) is the second source it can fetch.
    features.push("rain-sources");
    // Settings, Open data: keys for the sources that need one, and Get live in the data panel.
    features.push("open-data");
    // `model_new_from_place` (newplace.rs): the front end's New model from a place needs it.
    features.push("model-new-from-place");
    features
}

/// A line from the front end for the app's log (errors and warnings it can't show).
#[tauri::command]
pub(crate) fn ui_log(level: String, text: String) {
    eprintln!("ui {level}: {text}");
}

/// A model named on the command line (`logos-app <model>`), to open once NetLogo is ready.
#[tauri::command]
pub(crate) fn startup_model() -> Option<PathBuf> {
    std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|p| {
            // A Logos assignment (*.lga) opens too: the front end unpacks it first. A Logos
            // submission (*.lgs) is only named: checking one needs the assignment's model open,
            // so the front end says so (the installer registers both types).
            p.extension().is_some_and(|e| {
                e.eq_ignore_ascii_case("nlogox")
                    || e.eq_ignore_ascii_case("nlogo")
                    || e.eq_ignore_ascii_case(logos_experiment::assignment::ASSIGNMENT_EXTENSION)
                    || e.eq_ignore_ascii_case(logos_experiment::assignment::SUBMISSION_EXTENSION)
            })
        })
        .and_then(|p| std::path::absolute(p).ok())
}

/// The folder where new place models are saved by default: `Logos models` inside `base` (the user's Documents), made if it
/// is not there. Returns its path; when it cannot be made, `base` itself.
#[tauri::command]
pub(crate) fn models_folder(base: String) -> String {
    let dir = Path::new(&base).join("Logos models");
    if std::fs::create_dir_all(&dir).is_ok() {
        dir.to_string_lossy().into_owned()
    } else {
        base
    }
}

/// Autosaves now, when the window loses focus.
#[tauri::command]
pub(crate) async fn autosave_now(core: CoreState<'_>) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        core.autosave();
        Ok(())
    })
    .await
}

/// NetLogo's names by class, for highlighting.
#[tauri::command]
pub(crate) async fn language_names(
    core: CoreState<'_>,
) -> AppResult<netlogo::language::LanguageNames> {
    let core = core.inner().clone();
    blocking(move || language_names_of(&core)).await
}

/// NetLogo's names by class, for highlighting; read from the engine once.
pub(crate) fn language_names_of(core: &Core) -> AppResult<netlogo::language::LanguageNames> {
    if let Some(n) = core.language.lock().unwrap().clone() {
        return Ok(n);
    }
    let n = netlogo::language::load(&core.sessions()?.bridge()).map_err(AppError::new)?;
    *core.language.lock().unwrap() = Some(n.clone());
    Ok(n)
}

/// A font family installed on the computer.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FontFamily {
    family: String,
    monospace: bool,
}

/// The font families installed on the computer, sorted, for the font settings.
#[tauri::command]
pub(crate) async fn system_fonts() -> AppResult<Vec<FontFamily>> {
    blocking(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut out: std::collections::BTreeMap<String, bool> = Default::default();
        for face in db.faces() {
            if let Some((name, _)) = face.families.first() {
                // A family is monospaced when every face of it is.
                let mono = out.get(name).copied().unwrap_or(true) && face.monospaced;
                out.insert(name.clone(), mono);
            }
        }
        Ok(out
            .into_iter()
            .filter(|(f, _)| !f.starts_with('.'))
            .map(|(family, monospace)| FontFamily { family, monospace })
            .collect())
    })
    .await
}

/// Whether the handout's PDF is written by the app (Windows, through WebView2), not the print
/// dialog.
#[tauri::command]
pub(crate) fn handout_pdf_direct() -> bool {
    experiments::printpdf::DIRECT
}

/// Closes the main window, once the page has saved what was waiting.
#[tauri::command]
pub(crate) fn app_close(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.destroy();
    }
}

/// Writes an assignment's handout, a whole page, to `output` as a PDF.
#[tauri::command]
pub(crate) async fn handout_pdf(
    app: tauri::AppHandle,
    html: String,
    output: PathBuf,
) -> AppResult<()> {
    blocking(move || experiments::printpdf::write(&app, &html, &output)).await
}

/// Writes a page saved on disk (the whole assignment with a student's answers, unpacked by the
/// check) to `output` as a PDF.
#[tauri::command]
pub(crate) async fn page_pdf(
    app: tauri::AppHandle,
    page: PathBuf,
    output: PathBuf,
) -> AppResult<()> {
    blocking(move || {
        let html = std::fs::read_to_string(&page)
            .map_err(|e| AppError::new(format!("{}: {e}", page.display())))?;
        experiments::printpdf::write(&app, &html, &output)
    })
    .await
}

/// One folder of the model's folder, for the Files pane's read-only tree (`folderview`).
#[tauri::command]
pub(crate) async fn folder_list(
    core: CoreState<'_>,
    id: u64,
    path: String,
) -> AppResult<workspace::folderview::FolderListing> {
    let core = core.inner().clone();
    blocking(move || workspace::folderview::list(&model_path(&core, id)?, &path)).await
}

/// The first part of a text file in the model's folder, for the read-only text view.
#[tauri::command]
pub(crate) async fn folder_read_text(
    core: CoreState<'_>,
    id: u64,
    path: String,
) -> AppResult<workspace::folderview::TextView> {
    let core = core.inner().clone();
    blocking(move || workspace::folderview::read_text(&model_path(&core, id)?, &path)).await
}
