//! The Landscape tab and real places: the patch data and map of the 3D landscape, places, the
//! data panel's elevation, rain, roads and lakes, eras, reference runs and kept runs, and the
//! optional MapLibre and basemap downloads.

use serde_json::json;

use crate::commands::data::include_rain_in_code;
use crate::place;
use crate::session::{AppError, AppResult};
use crate::state::{Core, CoreState, blocking, model_dir};
use crate::view3d;

/// A picture or grid on disk resampled onto the 3D view's world (see `background.rs`): the width
/// and height, then RGBA pixels. `world` is `[min x, max x, min y, max y]` in the world's own
/// coordinates; `world_prj` is the `.prj` file that says what they are.
#[tauri::command]
pub(crate) async fn landscape_background(
    path: String,
    world: Option<[f64; 4]>,
    world_prj: Option<String>,
    width: u32,
    height: u32,
) -> AppResult<tauri::ipc::Response> {
    blocking(move || {
        let bytes = view3d::background::background(
            std::path::Path::new(&path),
            world,
            world_prj.as_deref().map(std::path::Path::new),
            width as usize,
            height as usize,
        )
        .map_err(AppError::new)?;
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
}

/// What the Settings page shows about the MapLibre package (`view3d::maplibre_pkg::Status`).
#[tauri::command]
pub(crate) fn maplibre_status(core: CoreState) -> view3d::maplibre_pkg::Status {
    view3d::maplibre_pkg::status(core.store.dir())
}

/// Downloads MapLibre's release, checks it against the pinned digest and installs it.
#[tauri::command]
pub(crate) async fn maplibre_install(
    core: CoreState<'_>,
) -> AppResult<view3d::maplibre_pkg::Status> {
    let core = core.inner().clone();
    blocking(move || {
        let (bytes, sha, source) = view3d::maplibre_pkg::fetch().map_err(AppError::new)?;
        view3d::maplibre_pkg::install_bytes(
            &bytes,
            &sha,
            view3d::maplibre_pkg::VERSION,
            &source,
            core.store.dir(),
        )
        .map_err(AppError::new)?;
        Ok(view3d::maplibre_pkg::status(core.store.dir()))
    })
    .await
}

/// Removes the installed MapLibre package.
#[tauri::command]
pub(crate) async fn maplibre_remove(
    core: CoreState<'_>,
) -> AppResult<view3d::maplibre_pkg::Status> {
    let core = core.inner().clone();
    blocking(move || {
        view3d::maplibre_pkg::remove(core.store.dir()).map_err(AppError::new)?;
        Ok(view3d::maplibre_pkg::status(core.store.dir()))
    })
    .await
}

/// Checks the installed files against their manifest; returns the number of files checked.
#[tauri::command]
pub(crate) async fn maplibre_verify(core: CoreState<'_>) -> AppResult<usize> {
    let core = core.inner().clone();
    blocking(move || view3d::maplibre_pkg::verify(core.store.dir()).map_err(AppError::new)).await
}

/// The newest MapLibre release on GitHub (asked only when the user presses "Check for updates").
#[tauri::command]
pub(crate) async fn maplibre_latest() -> AppResult<String> {
    blocking(|| view3d::maplibre_pkg::latest_release().map_err(AppError::new)).await
}

/// One installed MapLibre file, for the map view.
#[tauri::command]
pub(crate) async fn maplibre_file(
    core: CoreState<'_>,
    path: String,
) -> AppResult<tauri::ipc::Response> {
    let core = core.inner().clone();
    blocking(move || {
        Ok(tauri::ipc::Response::new(
            view3d::maplibre_pkg::read_file(core.store.dir(), &path).map_err(AppError::new)?,
        ))
    })
    .await
}

/// The world's corners as longitude and latitude (see `view3d::background::lonlat_corners`).
#[tauri::command]
pub(crate) fn landscape_lonlat(
    world: [f64; 4],
    world_prj: Option<String>,
    geographic: bool,
) -> AppResult<[[f64; 2]; 4]> {
    view3d::background::lonlat_corners(
        world,
        world_prj.as_deref().map(std::path::Path::new),
        geographic,
    )
    .map_err(AppError::new)
}

/// A range of a `.pmtiles` file, for the map's tile reader.
#[tauri::command]
pub(crate) async fn pmtiles_read(
    path: String,
    offset: u64,
    length: u64,
) -> AppResult<tauri::ipc::Response> {
    blocking(move || {
        Ok(tauri::ipc::Response::new(
            view3d::background::read_range(std::path::Path::new(&path), offset, length)
                .map_err(AppError::new)?,
        ))
    })
    .await
}

/// The numbers beside an area: size, patches at the patch size, size class and the estimated
/// download. Arithmetic only; no network.
#[tauri::command]
pub(crate) async fn real_places_summary(
    request: place::realplaces::PlaceRequest,
) -> AppResult<logos_geo::place::dto::SummaryDto> {
    blocking(move || place::realplaces::summary(&request).map_err(AppError::new)).await
}

/// The target of the data as the library takes it: an open model's own grid, or the area and
/// folder of a model the Build step will make.
pub(crate) fn real_places_target(
    core: &Core,
    target: &place::realplaces::PlaceTarget,
) -> AppResult<place::realplaces::Resolved> {
    place::realplaces::resolve(target, |id| {
        core.sessions()
            .and_then(|s| s.model_folder(id))
            .map_err(|e| e.message)
    })
    .map_err(AppError::new)
}

/// Asks the source how big the elevation tiles are and returns what the press will say: the
/// source, its host, size, license and credit line. Nothing is downloaded.
#[tauri::command]
pub(crate) async fn real_places_plan(
    core: CoreState<'_>,
    id: u64,
    want: place::realplaces::Want,
) -> AppResult<place::realplaces::FetchPlanDto> {
    let core = core.inner().clone();
    blocking(move || {
        let resolved = real_places_target(&core, &place::realplaces::PlaceTarget::Model { id })?;
        place::realplaces::plan(
            &resolved,
            &want,
            &place::realplaces::UreqTransport::default(),
        )
        .map_err(AppError::new)
    })
    .await
}

/// Fetches the sources the user pressed (`approved`, by catalog id: `glo30`) into the open
/// model's folder. Returns the job's number at once. Progress comes as `real-places-progress`
/// {job, item, done, total, unit, state, reason?, waitS?, tryN?, fileIndex, files, file, bytes}
/// and the end as `real-places-done` {job, ok, cancelled, failed, error, result, folder}; the
/// page reads the new world with `landscape_world_info`. `real_places_cancel` stops it inside
/// the file it is on. With `want.rain` and `chirps3` or `chirps2` in `approved`, the monthly
/// rain is fetched after the land; its events are {job, item, done, total, unit: "months", state, reason, http, waitS,
/// tryN, tryOf} (state `waiting` while the server is busy) and `real-places-done` carries `rain`.
#[tauri::command]
pub(crate) async fn real_places_import(
    core: CoreState<'_>,
    id: u64,
    want: place::realplaces::Want,
    approved: Vec<String>,
) -> AppResult<u64> {
    let core = core.inner().clone();
    blocking(move || {
        let resolved = real_places_target(&core, &place::realplaces::PlaceTarget::Model { id })?;
        let guard = place::realplaces::begin(&resolved.folder).map_err(AppError::new)?;
        let job = guard.id;
        let cache = core.store.dir().join("real-places-cache");
        place::gpccrain::set_cache_dir(cache.join("gpcc"));
        let emit = core.emit.clone();
        let model_core = core.clone();
        // The rain is pressed by name (`chirps3` or `chirps2`) and its years are in `want.rain`.
        let rain = want
            .rain
            .clone()
            .filter(|r| approved.iter().any(|a| a == &r.source));
        std::thread::spawn(move || {
            let outcome =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let net = place::realplaces::UreqTransport::default();
                    let mut land_done = place::realplaces::run(
                        &guard,
                        &resolved,
                        &want,
                        &approved,
                        &cache,
                        &net,
                        |p| emit("real-places-progress", json!(p)),
                    );
                    // The roads and lakes are in the folder: the model reads them (the elevation is
                    // connected by the page when it hears the job is over, and goes before them).
                    if land_done.written.iter().any(|w| {
                        w == place::realplaces::OSM_ROADS || w == place::realplaces::OSM_LAKES
                    }) && let Err(note) = connect_roads_lakes_in_model(&model_core, id)
                        && let Some(r) = land_done.result.as_mut()
                    {
                        r.notes.push(note);
                    }
                    match &rain {
                        Some(r) => {
                            let mut d = place::realplaces::run_rain(
                                &guard,
                                &resolved,
                                r,
                                &net,
                                land_done,
                                |e| emit("real-places-progress", json!(e)),
                            );
                            if let Some(rain) = d.rain.as_mut().filter(|r| r.ok && r.layer) {
                                wire_rain_into_model(&model_core, id, rain);
                            }
                            d
                        }
                        None => land_done,
                    }
                }));
            let done = outcome.unwrap_or_else(|_| place::realplaces::Finished {
                job,
                ok: false,
                cancelled: false,
                failed: vec![place::realplaces::GLO30.to_string()],
                error: Some(
                    "The download stopped unexpectedly. Nothing was added to the model.".into(),
                ),
                result: None,
                folder: resolved.folder.clone(),
                rain: None,
                written: Vec::new(),
            });
            // The slot is free before the page hears the job is over, so it may start again.
            drop(guard);
            emit("real-places-done", json!(done));
        });
        Ok(job)
    })
    .await
}

/// Every rain source Logos knows, judged for a place and the years the model needs: for each,
/// whether it covers the place, covers the whole span or part of it (which years), or is outside
/// the era; and whether it is `ready`, `needs your account` or `coming soon`. `eras` (pairs of
/// first and last year) gives the default span; with none it is 2016 to 2020. No network.
#[tauri::command]
pub(crate) async fn rain_sources_for_place(
    request: place::rainsrc::Request,
) -> AppResult<place::rainsrc::Dto> {
    blocking(move || place::rainsrc::sources_for(&request).map_err(AppError::new)).await
}

/// Makes the model read the roads and lakes the job wrote (`place::roadlake::apply`), as one undoable edit.
/// The words of the failure or of what the user must still do come back for the page's notes.
fn connect_roads_lakes_in_model(core: &Core, id: u64) -> Result<(), String> {
    let path = core
        .sessions()
        .and_then(|s| s.get(id))
        .map_err(|e| e.message)?
        .path
        .clone();
    let folder = path
        .parent()
        .filter(|d| d.is_dir() && path.is_absolute())
        .ok_or("The roads and lakes are in the model's folder, but the model is not saved, so its code was not changed.")?
        .to_owned();
    let want = place::roadlake::held(&folder);
    let mut note = None;
    core.sessions()
        .and_then(|s| {
            s.edit_as(id, "user", &mut |m| {
                note = place::roadlake::apply(m, want)?.note;
                Ok("Connected the place's roads and lakes to the model".into())
            })
        })
        .map_err(|e| {
            format!(
                "The roads and lakes are in the model's folder, but the model's code could not be changed to read them: {}",
                e.message
            )
        })?;
    note.map_or(Ok(()), Err)
}

fn wire_rain_into_model(core: &Core, id: u64, rain: &mut place::realrain::RainResult) {
    match include_rain_in_code(core, id) {
        Ok(()) => rain.wired = true,
        Err(note) => rain.read_note = Some(note),
    }
}

/// Stops a job inside the file it is on. What was downloaded of the file is kept, and the next
/// press resumes it.
#[tauri::command]
pub(crate) fn real_places_cancel(job: u64) {
    place::realplaces::cancel(job);
}

/// What the Settings page shows about each downloadable basemap (`view3d::basemap_pkg::Status`).
#[tauri::command]
pub(crate) fn basemap_status(core: CoreState) -> Vec<view3d::basemap_pkg::Status> {
    view3d::basemap_pkg::status(core.store.dir())
}

/// Downloads a basemap from its release, checks it against the pinned digest and installs it.
#[tauri::command]
pub(crate) async fn basemap_install(
    core: CoreState<'_>,
    id: String,
) -> AppResult<Vec<view3d::basemap_pkg::Status>> {
    let core = core.inner().clone();
    blocking(move || {
        let p = view3d::basemap_pkg::package(&id).map_err(AppError::new)?;
        let bytes = view3d::basemap_pkg::fetch(p).map_err(AppError::new)?;
        view3d::basemap_pkg::install_bytes(core.store.dir(), p, &bytes).map_err(AppError::new)?;
        Ok(view3d::basemap_pkg::status(core.store.dir()))
    })
    .await
}

/// Removes an installed basemap.
#[tauri::command]
pub(crate) async fn basemap_remove(
    core: CoreState<'_>,
    id: String,
) -> AppResult<Vec<view3d::basemap_pkg::Status>> {
    let core = core.inner().clone();
    blocking(move || {
        let p = view3d::basemap_pkg::package(&id).map_err(AppError::new)?;
        view3d::basemap_pkg::remove(core.store.dir(), p).map_err(AppError::new)?;
        Ok(view3d::basemap_pkg::status(core.store.dir()))
    })
    .await
}

/// A range of an installed basemap, for the map's tile reader (checked against the pinned hash).
#[tauri::command]
pub(crate) async fn basemap_read(
    core: CoreState<'_>,
    id: String,
    offset: u64,
    length: u64,
) -> AppResult<tauri::ipc::Response> {
    let core = core.inner().clone();
    blocking(move || {
        let p = view3d::basemap_pkg::package(&id).map_err(AppError::new)?;
        Ok(tauri::ipc::Response::new(
            view3d::basemap_pkg::read_range(core.store.dir(), p, offset, length)
                .map_err(AppError::new)?,
        ))
    })
    .await
}

/// The gis files the model's code loads (`view3d::gislayers::GisFiles`).
#[tauri::command]
pub(crate) async fn landscape_gis_files(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<view3d::gislayers::GisFiles> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.gis_files(id)).await
}

/// Vector files as GeoJSON in the world's coordinates or in longitude and latitude
/// (`view3d::gislayers::load_vectors`).
/// What the model's `logos.toml` says about its world, or nothing (`view3d::gislayers::WorldInfo`).
#[tauri::command]
pub(crate) async fn landscape_world_info(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Option<view3d::gislayers::WorldInfo>> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.world_info(id)).await
}

/// Makes the open model read its downloaded elevation (`place::elevmodel::connect`): a patch variable
/// `elevation`, `extensions [ gis ]`, a `load-elevation` procedure and its call in `setup`, as one
/// undoable edit. The page calls it after `real-places-done` with an elevation result.
#[tauri::command]
pub(crate) async fn model_connect_elevation(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<place::elevmodel::Connected> {
    let core = core.inner().clone();
    blocking(move || place::elevmodel::connect(&*core.sessions()?, id)).await
}

/// Makes the open model say what its folder holds: the Info text names the elevation and the rain, and the Interface gets a monitor
/// and a plot of the rain (`placeshow`). One undoable edit; true when the model changed. The page calls it after a download.
#[tauri::command]
pub(crate) async fn model_show_place_data(core: CoreState<'_>, id: u64) -> AppResult<bool> {
    let core = core.inner().clone();
    blocking(move || place::placeshow::show_place_data(&*core.sessions()?, id)).await
}

/// Opening a model whose folder has a downloaded elevation its code never reads: connects it (`place::elevmodel::connect_if_pending`).
/// `None` when there is nothing to do.
#[tauri::command]
pub(crate) async fn model_connect_elevation_pending(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Option<place::elevmodel::Connected>> {
    let core = core.inner().clone();
    blocking(move || place::elevmodel::connect_if_pending(&*core.sessions()?, id)).await
}

/// Makes `name` the world's current era set in the model's `logos.toml` (`view3d::gislayers::set_era_set`): two keys change and the code is not
/// touched. To undo, choose the previous set again.
#[tauri::command]
pub(crate) async fn landscape_set_era_set(
    core: CoreState<'_>,
    id: u64,
    name: String,
) -> AppResult<view3d::gislayers::WorldInfo> {
    let core = core.inner().clone();
    blocking(move || {
        let dir = model_dir(&core, id)?;
        view3d::gislayers::set_era_set(&dir, &name).map_err(AppError::new)
    })
    .await
}

/// Adds a place to a model that has none: `data/place.prj` and `[landscape.place]` beside the saved model (`modelplace`). With
/// `fit_world` the world takes the box's grid (the front end resizes it with `model_edit_widget`); without, the patch size is the box's
/// width over the world's and the box must be the world's shape.
#[tauri::command]
pub(crate) async fn model_set_place(
    core: CoreState<'_>,
    id: u64,
    area: place::modelplace::PlaceArea,
    patch_size_m: f64,
    fit_world: bool,
    name: Option<String>,
) -> AppResult<place::modelplace::PlaceInfo> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?.get(id)?;
        // An untitled model has no folder to keep the place in: say so before anything else.
        if !s.path.is_file() {
            return Err(AppError::new(
                "Save the model first: the place is kept beside it, in logos.toml.",
            ));
        }
        let dir = model_dir(&core, id)?;
        let view = s.widgets().into_iter().find_map(|w| match w.data {
            logos_nlogox::WidgetData::View {
                min_pxcor,
                max_pxcor,
                min_pycor,
                max_pycor,
                ..
            } => Some([
                i64::from(min_pxcor),
                i64::from(max_pxcor),
                i64::from(min_pycor),
                i64::from(max_pycor),
            ]),
            _ => None,
        });
        let info = place::modelplace::set_place(&dir, &s.path, area, patch_size_m, fit_world, view)
            .map_err(AppError::new)?;
        // The place has a name, so the hub, the Data panel and the World card can say which place it is.
        place::newplace::name_the_world(&dir, name.as_deref())?;
        Ok(info)
    })
    .await
}

/// The model's file of names for its map (docs/feature-labels.md), as text; read only, from inside the model's folder.
#[tauri::command]
pub(crate) async fn model_feature_labels(
    core: CoreState<'_>,
    id: u64,
    file: String,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.feature_labels(id, &file)).await
}

/// A recording the model ships beside it, for the 3D view's "compare with a usual year" (`view3d::gislayers::reference_recording`).
#[tauri::command]
pub(crate) async fn landscape_reference(
    core: CoreState<'_>,
    id: u64,
    folder: String,
) -> AppResult<view3d::gislayers::ReferenceRecording> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.reference_recording(id, &folder)).await
}

/// Whether the recording the model names is there and current (`view3d::gislayers::reference_status`).
#[tauri::command]
pub(crate) async fn landscape_reference_status(
    core: CoreState<'_>,
    id: u64,
    folder: String,
) -> AppResult<view3d::gislayers::ReferenceStatus> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.reference_status(id, &folder)).await
}

/// Makes the recording the model's reference line names, on the saved file, in a process of its own (`view3d::gislayers::make_reference`).
#[tauri::command]
pub(crate) async fn landscape_make_reference(
    core: CoreState<'_>,
    id: u64,
    value: Option<f64>,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || core.sessions()?.make_reference(id, value)).await
}

/// Keeps the run the user made: made again from the saved model with its seed and settings, checked to end the same, as `runs/<slug>/`.
#[tauri::command]
pub(crate) async fn landscape_keep_run(
    core: CoreState<'_>,
    id: u64,
    name: String,
    seed: Option<i64>,
) -> AppResult<logos_landscape_record::runs::Kept> {
    let core = core.inner().clone();
    blocking(move || view3d::runs::keep_run(&*core.sessions()?, id, &name, seed)).await
}

/// The model's reference recording and its kept runs, the reference first, then the kept runs newest first.
#[tauri::command]
pub(crate) async fn landscape_runs(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Vec<logos_landscape_record::runs::RunEntry>> {
    let core = core.inner().clone();
    blocking(move || view3d::runs::list(&*core.sessions()?, id)).await
}

/// One run read back (`reference/...` or `runs/...`): its recording, run.toml, grids and frames.
#[tauri::command]
pub(crate) async fn landscape_run(
    core: CoreState<'_>,
    id: u64,
    folder: String,
) -> AppResult<logos_landscape_record::runs::RunData> {
    let core = core.inner().clone();
    blocking(move || view3d::runs::read(&*core.sessions()?, id, &folder)).await
}

/// Renames a kept run; returns its new folder.
#[tauri::command]
pub(crate) async fn landscape_run_rename(
    core: CoreState<'_>,
    id: u64,
    folder: String,
    name: String,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || view3d::runs::rename(&*core.sessions()?, id, &folder, &name)).await
}

/// Deletes a kept run's folder, and nothing else.
#[tauri::command]
pub(crate) async fn landscape_run_delete(
    core: CoreState<'_>,
    id: u64,
    folder: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || view3d::runs::delete(&*core.sessions()?, id, &folder)).await
}

/// Keeps a PNG picture (at most 2 MB) with a kept run.
#[tauri::command]
pub(crate) async fn landscape_run_picture(
    core: CoreState<'_>,
    id: u64,
    folder: String,
    png: Vec<u8>,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || view3d::runs::set_picture(&*core.sessions()?, id, &folder, &png)).await
}

/// A run's picture as a data URL, or null.
#[tauri::command]
pub(crate) async fn landscape_run_picture_get(
    core: CoreState<'_>,
    id: u64,
    folder: String,
) -> AppResult<Option<String>> {
    let core = core.inner().clone();
    blocking(move || view3d::runs::picture(&*core.sessions()?, id, &folder)).await
}

/// Makes a stale kept run again on the saved model from its seed and settings.
#[tauri::command]
pub(crate) async fn landscape_run_remake(
    core: CoreState<'_>,
    id: u64,
    folder: String,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || view3d::runs::remake(&*core.sessions()?, id, &folder)).await
}

#[tauri::command]
pub(crate) async fn landscape_vectors(
    paths: Vec<String>,
    world_prj: Option<String>,
    lonlat: bool,
    geographic: bool,
) -> AppResult<Vec<view3d::gislayers::VectorLayer>> {
    blocking(move || {
        view3d::gislayers::load_vectors(
            &paths,
            world_prj.as_deref().map(std::path::Path::new),
            if lonlat {
                view3d::gislayers::Space::LonLat
            } else {
                view3d::gislayers::Space::World
            },
            geographic,
        )
        .map_err(AppError::new)
    })
    .await
}
