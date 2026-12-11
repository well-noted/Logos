//! A project's data files: adding and checking the user's own files, previews and data
//! dictionaries, and open data fetched with the user's own key.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::json;

use crate::commands::landscape::real_places_target;
use crate::place;
use crate::session::{AppError, AppResult};
use crate::state::{Core, CoreState, blocking, model_dir, model_path};
use crate::view3d;
use crate::workspace;

/// Includes the rain series in the model's code (`rain.nls`), once. The error is a human-readable
/// message.
pub(crate) fn include_rain_in_code(core: &Core, id: u64) -> Result<(), String> {
    core.sessions()
        .and_then(|s| {
            s.edit_as(id, "user", &mut |m| {
                let code = m.code().map_err(|e| e.to_string())?;
                let after = logos_capabilities::rainmodel::call_in_setup(
                    &logos_capabilities::rainmodel::include_in_code(&code),
                )
                .0;
                if after != code {
                    m.set_code(&after).map_err(|e| e.to_string())?;
                }
                Ok("Included the rain series".into())
            })
        })
        .map(|_| ())
        .map_err(|e| {
            format!(
                "The rain is part of the model's world, but the model's code could not be changed to use it: {}",
                e.message
            )
        })
}

/// What Settings, Open data shows: each source that needs a key, whether a key is saved (never
/// the key), and which sources the user has allowed Logos to connect to.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpenDataView {
    needs_passphrase: bool,
    cards: Vec<place::opendata::Card>,
}

fn opendata_store(core: &Core) -> Result<Box<dyn logos_secrets::SecretStore>, AppError> {
    let pass = core.passphrase.lock().unwrap().clone();
    workspace::project::open_store(pass.as_deref()).map_err(|e| AppError::new(e.to_string()))
}

fn needs_passphrase(e: &AppError) -> bool {
    e.message.contains("needs-passphrase")
}

#[tauri::command]
pub(crate) async fn opendata_cards(core: CoreState<'_>) -> AppResult<OpenDataView> {
    let core = core.inner().clone();
    blocking(move || match opendata_store(&core) {
        Ok(store) => Ok(OpenDataView {
            needs_passphrase: false,
            cards: place::opendata::cards(store.as_ref()).map_err(AppError::new)?,
        }),
        Err(e) if needs_passphrase(&e) => Ok(OpenDataView {
            needs_passphrase: true,
            cards: place::opendata::cards_locked(),
        }),
        Err(e) => Err(e),
    })
    .await
}

/// Saves a key in the credential store (user scope). The value is not logged or returned.
#[tauri::command]
pub(crate) async fn opendata_key_set(
    core: CoreState<'_>,
    id: String,
    value: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let mut store = opendata_store(&core)?;
        place::opendata::set_key(store.as_mut(), &id, &value).map_err(AppError::new)
    })
    .await
}

#[tauri::command]
pub(crate) async fn opendata_key_remove(core: CoreState<'_>, id: String) -> AppResult<bool> {
    let core = core.inner().clone();
    blocking(move || {
        let mut store = opendata_store(&core)?;
        place::opendata::remove_key(store.as_mut(), &id).map_err(AppError::new)
    })
    .await
}

/// Asks the provider whether the saved key is accepted. Sends the key to that provider only,
/// and only when the user pressed Test.
#[tauri::command]
pub(crate) async fn opendata_test(
    core: CoreState<'_>,
    id: String,
) -> AppResult<place::opendata::TestOutcome> {
    let core = core.inner().clone();
    blocking(move || {
        let store = opendata_store(&core)?;
        place::opendata::test(&place::opendata::UreqHttp::default(), store.as_ref(), &id)
            .map_err(AppError::new)
    })
    .await
}

/// The question the page asks before the first request to a source.
#[tauri::command]
pub(crate) fn opendata_consent(id: String) -> AppResult<place::opendata::Consent> {
    place::opendata::consent_question(&id).map_err(AppError::new)
}

/// Gets the elevation or the rain live, with the saved key, into the open model's `data/`
/// folder. Refused unless the user has allowed this source (Settings' `openDataApproved`).
/// Returns the job's number at once; `opendata-progress` {job, source, state, text} and one
/// `opendata-done` {job, source, ok, cancelled, text, files, credit, bytes, unchanged} follow.
/// `real_places_cancel` stops it.
#[tauri::command]
pub(crate) async fn opendata_live(
    core: CoreState<'_>,
    id: u64,
    source: String,
    from: Option<i32>,
    to: Option<i32>,
) -> AppResult<u64> {
    let core = core.inner().clone();
    blocking(move || {
        let src = place::opendata::source(&source)
            .filter(|s| s.kind != place::opendata::Kind::KeyOnly)
            .ok_or_else(|| AppError::new("Logos cannot download from that source yet."))?;
        let approved = place::opendata::approved_from(
            core.settings.lock().unwrap().other.get("openDataApproved"),
        );
        if !place::opendata::is_approved(&approved, src.id) {
            return Err(AppError::new(format!(
                "You have not allowed Logos to connect to {} yet.",
                src.host
            )));
        }
        let resolved = real_places_target(&core, &place::realplaces::PlaceTarget::Model { id })?;
        let guard = place::realplaces::begin(&resolved.folder).map_err(AppError::new)?;
        let job = guard.id;
        let cache = core.store.dir().join("open-data-cache");
        let emit = core.emit.clone();
        let model_core = core.clone();
        std::thread::spawn(move || {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let store = match opendata_store(&model_core) {
                    Ok(s) => s,
                    Err(e) => {
                        return place::opendata::Outcome {
                            source: src.id.into(),
                            ok: false,
                            cancelled: false,
                            text: format!(
                                "The credential store could not be opened: {}",
                                e.message
                            ),
                            files: Vec::new(),
                            credit: None,
                            bytes: 0,
                            unchanged: true,
                        };
                    }
                };
                let http = place::opendata::UreqHttp::default();
                let live = place::opendata::Live {
                    http: &http,
                    store: store.as_ref(),
                    cancel: &guard.cancel,
                    cache: &cache,
                    key_in_url: place::opendata::KEY_IN_URL_ALLOWED,
                };
                let mut say = |e: place::opendata::Event| emit("opendata-progress", json!(e));
                match src.kind {
                    place::opendata::Kind::Elevation => place::opendata::live_elevation(
                        &live,
                        job,
                        &resolved.spec,
                        resolved.patch_size_m,
                        &resolved.folder,
                        &mut say,
                    ),
                    _ => {
                        let area = resolved.spec.region().map(|r| r.bbox());
                        match (area, from, to) {
                            (Ok(a), Some(f), Some(t)) => {
                                let out = place::opendata::live_rain(
                                    &live,
                                    job,
                                    a,
                                    f,
                                    t,
                                    &resolved.folder,
                                    &mut say,
                                );
                                let mut out = out;
                                if out.ok
                                    && let Err(note) = include_rain_in_code(&model_core, id)
                                {
                                    out.text.push(' ');
                                    out.text.push_str(&note);
                                }
                                out
                            }
                            (Err(e), _, _) => place::opendata::Outcome {
                                source: src.id.into(),
                                ok: false,
                                cancelled: false,
                                text: e.to_string(),
                                files: Vec::new(),
                                credit: None,
                                bytes: 0,
                                unchanged: true,
                            },
                            _ => place::opendata::Outcome {
                                source: src.id.into(),
                                ok: false,
                                cancelled: false,
                                text: "Choose the first and last year of the rain first.".into(),
                                files: Vec::new(),
                                credit: None,
                                bytes: 0,
                                unchanged: true,
                            },
                        }
                    }
                }
            }));
            let done = outcome.unwrap_or_else(|_| place::opendata::Outcome {
                source: src.id.into(),
                ok: false,
                cancelled: false,
                text: "The download stopped unexpectedly. Nothing was changed.".into(),
                files: Vec::new(),
                credit: None,
                bytes: 0,
                unchanged: true,
            });
            drop(guard);
            emit(
                "opendata-done",
                json!({
                    "job": job, "source": done.source, "ok": done.ok, "cancelled": done.cancelled,
                    "text": done.text, "files": done.files, "credit": done.credit,
                    "bytes": done.bytes, "unchanged": done.unchanged,
                }),
            );
        });
        Ok(job)
    })
    .await
}

/// Checks a file for "Add my own file" without writing anything (`workspace::dataadd::check_file`): against an open model, or against the area
/// and patch size the new-place page holds.
#[tauri::command]
pub(crate) async fn data_check_file(
    core: CoreState<'_>,
    target: workspace::dataadd::CheckTarget,
    path: PathBuf,
    kind: Option<String>,
    units: Option<String>,
) -> AppResult<workspace::dataadd::FileCheck> {
    let core = core.inner().clone();
    blocking(move || {
        let world = match target {
            workspace::dataadd::CheckTarget::Model { id } => {
                workspace::dataadd::WorldSpec::of_folder(&model_dir(&core, id)?)
            }
            workspace::dataadd::CheckTarget::Area { area, patch_size_m } => {
                workspace::dataadd::WorldSpec::of_area(area, patch_size_m).map_err(AppError::new)?
            }
        };
        Ok(workspace::dataadd::check_file(
            &world,
            &path,
            kind.as_deref(),
            units.as_deref(),
        ))
    })
    .await
}

/// Adds the file to the model's folder with its credit (`workspace::dataadd::add_file`); refused without the author's answer that they have the
/// right to use it. Logos uploads nothing.
#[tauri::command]
pub(crate) async fn data_add_file(
    core: CoreState<'_>,
    id: u64,
    path: PathBuf,
    layer: workspace::dataadd::NewLayer,
) -> AppResult<view3d::gislayers::WorldInfo> {
    let core = core.inner().clone();
    blocking(move || {
        let model = model_path(&core, id)?;
        let dir = model_dir(&core, id)?;
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        workspace::dataadd::add_file(&dir, &model, &path, &layer, &today)?;
        view3d::gislayers::world_info(&dir)
            .ok_or_else(|| AppError::new("the world did not read back"))
    })
    .await
}

/// Undoes `data_add_file`: the layer's folder moves to `data/.removed/` and its entries leave `logos.toml` and `ATTRIBUTION.md`.
#[tauri::command]
pub(crate) async fn data_remove_file(
    core: CoreState<'_>,
    id: u64,
    name: String,
) -> AppResult<view3d::gislayers::WorldInfo> {
    let core = core.inner().clone();
    blocking(move || {
        let dir = model_dir(&core, id)?;
        workspace::dataadd::remove_added(&dir, &name)?;
        view3d::gislayers::world_info(&dir)
            .ok_or_else(|| AppError::new("the world did not read back"))
    })
    .await
}

/// A table preview of a project file and its data dictionary.
#[tauri::command]
pub(crate) async fn data_preview(
    core: CoreState<'_>,
    id: u64,
    path: String,
) -> AppResult<workspace::data::DataPreview> {
    let core = core.inner().clone();
    blocking(move || workspace::data::preview(&model_path(&core, id)?, &path)).await
}

/// Writes a file's data dictionary, and names it in `logos.toml`.
#[tauri::command]
pub(crate) async fn dictionary_save(
    core: CoreState<'_>,
    id: u64,
    path: String,
    dictionary: workspace::data::DictionaryView,
) -> AppResult<workspace::data::DataPreview> {
    let core = core.inner().clone();
    blocking(move || workspace::data::save_dictionary(&model_path(&core, id)?, &path, &dictionary))
        .await
}
