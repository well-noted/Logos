//! NetLogo and the engines behind runs: the engine's status and NetLogo's home, getting NetLogo,
//! NetLogo and Logos extensions, the LLM bridge's setup, and the language-model calls a run made.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::calllog;
use crate::llmbridge;
use crate::logosext;
use crate::netlogo;
use crate::session::{AppError, AppResult};
use crate::state::{Core, CoreState, EngineStatus, blocking};

#[tauri::command]
pub(crate) fn engine_status(core: CoreState) -> EngineStatus {
    core.engine.lock().unwrap().clone()
}

#[tauri::command]
pub(crate) async fn engine_set_home(core: CoreState<'_>, path: PathBuf) -> AppResult<EngineStatus> {
    let core = core.inner().clone();
    blocking(move || {
        if netlogo::engine::install_version(&path).is_none() {
            return Err(AppError::new(format!(
                "{} doesn't look like a NetLogo folder: it has no app\\netlogo-<version>.jar",
                path.display()
            )));
        }
        core.settings.lock().unwrap().netlogo_home = Some(path);
        core.save_settings();
        core.start_engine();
        Ok(core.engine.lock().unwrap().clone())
    })
    .await
}

#[tauri::command]
pub(crate) async fn engine_restart(core: CoreState<'_>) -> AppResult<EngineStatus> {
    let core = core.inner().clone();
    blocking(move || {
        core.start_engine();
        Ok(core.engine.lock().unwrap().clone())
    })
    .await
}

/// What the Get NetLogo button needs: whether NetLogo 7.0.4 is missing (the button shows only
/// then), the installer for this computer, and a download in progress or finished.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NetLogoGetInfo {
    /// NetLogo 7.0.4 was not found, by the same lookup the engine uses.
    needed: bool,
    version: &'static str,
    /// None when NetLogo 7.0.4 has no installer for this computer.
    installer: Option<NetLogoInstallerInfo>,
    /// The checked installer waiting to be run, if one was downloaded this session.
    downloaded: Option<String>,
    downloading: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct NetLogoInstallerInfo {
    file_name: &'static str,
    size: u64,
    kind: netlogo::netlogo_get::Kind,
    url: String,
    /// The private folder of the latest download, once there is one.
    folder: Option<String>,
}

static NETLOGO_GET: netlogo::netlogo_get::Jobs = netlogo::netlogo_get::Jobs::new();

/// Looks for NetLogo again, as the engine does, and says whether the button shows. No network.
#[tauri::command]
pub(crate) async fn netlogo_get_info(core: CoreState<'_>) -> AppResult<NetLogoGetInfo> {
    let core = core.inner().clone();
    blocking(move || {
        let (installs, _) = core.netlogo_install();
        let (done, downloading, dir) = NETLOGO_GET.snapshot();
        Ok(NetLogoGetInfo {
            needed: netlogo::netlogo_get::needed(&installs),
            version: netlogo::netlogo_get::VERSION,
            installer: netlogo::netlogo_get::installer_here().map(|i| NetLogoInstallerInfo {
                file_name: i.file_name,
                size: i.size,
                kind: i.kind,
                url: i.url(),
                folder: dir.map(|d| d.display().to_string()),
            }),
            downloaded: done.map(|p| p.display().to_string()),
            downloading,
        })
    })
    .await
}

/// Starts the download after the user's click; returns the job's number at once. Progress comes
/// as `netlogo-get-progress` {job, state: downloading | done | failed | cancelled, done, total,
/// path?, error?}. The file is checked (size and SHA-256) before `done`.
#[tauri::command]
pub(crate) async fn netlogo_get_start(core: CoreState<'_>) -> AppResult<u64> {
    let core = core.inner().clone();
    blocking(move || {
        let installer = netlogo::netlogo_get::installer_here().ok_or_else(|| {
            AppError::new(format!(
                "NetLogo {} has no installer for this computer. Get NetLogo from https://www.netlogo.org/download/.",
                netlogo::netlogo_get::VERSION
            ))
        })?;
        let begun = NETLOGO_GET.begin().map_err(AppError::new)?;
        let job = begun.job;
        let emit = core.emit.clone();
        std::thread::spawn(move || {
            let netlogo::netlogo_get::Begun {
                cancel,
                slot,
                old_dir,
                ..
            } = begun;
            let total = installer.size;
            let event = |state: &str, done: u64, path: Option<&Path>, error: Option<String>| {
                emit(
                    "netlogo-get-progress",
                    json!({ "job": job, "state": state, "done": done, "total": total,
                            "path": path.map(|p| p.display().to_string()), "error": error }),
                )
            };
            // Any panic ends as a failed download, and the slot is freed when `slot` drops.
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let temp = std::env::temp_dir();
                // Removes the last download's folder (unless an installer runs from it) and any
                // left by a crash.
                netlogo::netlogo_get::clean_old(
                    &temp,
                    std::time::Duration::from_secs(86_400),
                    old_dir.as_deref(),
                    NETLOGO_GET.running().as_deref(),
                );
                event("downloading", 0, None, None);
                let dir = netlogo::netlogo_get::private_dir(&temp)
                    .map_err(|e| netlogo::netlogo_get::Failure::Disk(e.to_string()))?;
                NETLOGO_GET.set_dir(dir.clone());
                let mut last = std::time::Instant::now();
                netlogo::netlogo_get::download(installer, &installer.url(), &dir, &cancel, &mut |n| {
                    if last.elapsed() >= std::time::Duration::from_millis(200) {
                        last = std::time::Instant::now();
                        event("downloading", n, None, None);
                    }
                })
            }))
            .unwrap_or_else(|_| {
                Err(netlogo::netlogo_get::Failure::Disk(
                    "the download stopped unexpectedly".into(),
                ))
            });
            if let Ok(path) = &outcome {
                NETLOGO_GET.set_done(path.clone());
            }
            drop(slot);
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match outcome {
                Ok(path) => event("done", total, Some(&path), None),
                Err(netlogo::netlogo_get::Failure::Cancelled) => event("cancelled", 0, None, None),
                Err(e) => event("failed", 0, None, Some(e.to_string())),
            }));
        });
        Ok(job)
    })
    .await
}

/// Stops the download after its current piece and removes the partial file.
#[tauri::command]
pub(crate) fn netlogo_get_cancel() {
    NETLOGO_GET.cancel();
}

/// Runs the installer the user downloaded (only that file, checked again first): Windows runs
/// it with Windows Installer, macOS opens the disk image, and Linux (a tarball) opens its folder.
/// Only on the user's click; the installer shows its own windows.
#[tauri::command]
pub(crate) async fn netlogo_get_run_installer() -> AppResult<()> {
    blocking(move || {
        let path = NETLOGO_GET.snapshot().0.ok_or_else(|| {
            AppError::new("There is no downloaded NetLogo installer to run. Download it first.")
        })?;
        let installer = netlogo::netlogo_get::installer_here()
            .ok_or_else(|| AppError::new("NetLogo has no installer for this computer."))?;
        if !netlogo::netlogo_get::is_good_file(&path, installer) {
            NETLOGO_GET.clear_done();
            return Err(AppError::new(
                "The downloaded file is gone or changed, so it won't be run. Download it again.",
            ));
        }
        let mut cmd = match installer.kind {
            netlogo::netlogo_get::Kind::WindowsMsi => {
                let mut c = std::process::Command::new("msiexec");
                c.arg("/i").arg(&path);
                c
            }
            netlogo::netlogo_get::Kind::MacDmg => {
                let mut c = std::process::Command::new("open");
                c.arg(&path);
                c
            }
            netlogo::netlogo_get::Kind::LinuxTgz => {
                let mut c = std::process::Command::new("xdg-open");
                c.arg(path.parent().unwrap_or(Path::new(".")));
                c
            }
        };
        cmd.spawn()
            .map(|_| NETLOGO_GET.mark_running())
            .map_err(|e| AppError::new(format!("Couldn't start the installer: {e}")))
    })
    .await
}

#[tauri::command]
pub(crate) async fn llm_runs(dir: PathBuf) -> AppResult<Json> {
    blocking(move || calllog::runs(&dir)).await
}

#[tauri::command]
pub(crate) async fn llm_calls(dir: PathBuf, run: u64) -> AppResult<Json> {
    blocking(move || calllog::calls(&dir, run)).await
}

#[tauri::command]
pub(crate) fn llm_prices_path() -> AppResult<PathBuf> {
    calllog::prices_path()
}

#[tauri::command]
pub(crate) async fn bridge_state(core: CoreState<'_>, id: u64) -> AppResult<llmbridge::State> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        llmbridge::state(&s, id, &|n| core.key_set(n))
    })
    .await
}

#[tauri::command]
pub(crate) async fn bridge_preview_add(core: CoreState<'_>, id: u64) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        llmbridge::preview_add(&s, id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn bridge_add(
    core: CoreState<'_>,
    id: u64,
    provider: logos_llm::bridge::ProviderSettings,
    agent_type: String,
) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        llmbridge::add(&s, id, provider, &agent_type)
    })
    .await
}

#[tauri::command]
pub(crate) async fn bridge_save(
    core: CoreState<'_>,
    id: u64,
    settings: logos_llm::bridge::BridgeSettings,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        llmbridge::save(&s, id, &settings)
    })
    .await
}

#[tauri::command]
pub(crate) async fn bridge_use_address(
    core: CoreState<'_>,
    id: u64,
    address: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        llmbridge::use_address(&s, id, &address)
    })
    .await
}

#[tauri::command]
pub(crate) async fn bridge_add_address_input(
    core: CoreState<'_>,
    id: u64,
    name: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        llmbridge::add_address_input(&s, id, &name)
    })
    .await
}

#[tauri::command]
pub(crate) async fn bridge_wire(
    core: CoreState<'_>,
    id: u64,
    place: String,
    agent_type: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        llmbridge::wire(&s, id, &place, &agent_type)
    })
    .await
}

#[tauri::command]
pub(crate) async fn bridge_start(core: CoreState<'_>, id: u64) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        llmbridge::start(&s, id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn bridge_test(
    core: CoreState<'_>,
    id: u64,
    agent_type: String,
) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        llmbridge::test_call(&s, id, &agent_type)
    })
    .await
}

/// One extension in the panel: NetLogo's entry, if it has one, and where it is installed.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NetLogoExtension {
    code_name: String,
    entry: Option<netlogo::nlext::CatalogEntry>,
    found: Vec<netlogo::nlext::Found>,
    used_by_model: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NetLogoExtensions {
    extensions: Vec<NetLogoExtension>,
    /// `online`, `saved` (the copy from the last time the list was read) or `none`.
    source: String,
    /// Why the list couldn't be read online.
    error: Option<String>,
    user_dir: Option<PathBuf>,
    model_dir: Option<PathBuf>,
    netlogo_home: Option<PathBuf>,
}

/// NetLogo's list of extensions: online when asked or when there is no saved copy, otherwise
/// the copy saved in the app data folder the last time.
fn extension_catalog(
    core: &Core,
    refresh: bool,
) -> (Vec<netlogo::nlext::CatalogEntry>, String, Option<String>) {
    let saved = core.store.dir().join("netlogo-libraries.conf");
    let read_saved = || {
        std::fs::read_to_string(&saved)
            .ok()
            .and_then(|t| netlogo::nlext::parse_catalog(&t).ok())
    };
    if !refresh && let Some(c) = read_saved() {
        return (c, "saved".into(), None);
    }
    let url = format!("{}/libraries.conf", netlogo::nlext::library_url());
    let online = netlogo::nlext::download(&url).and_then(|bytes| {
        let text = String::from_utf8(bytes).map_err(|_| "the list isn't text".to_owned())?;
        let c = netlogo::nlext::parse_catalog(&text)?;
        let _ = std::fs::write(&saved, &text);
        Ok(c)
    });
    match online {
        Ok(c) => (c, "online".into(), None),
        Err(e) => match read_saved() {
            Some(c) => (c, "saved".into(), Some(e)),
            None => (Vec::new(), "none".into(), Some(e)),
        },
    }
}

fn extension_folders(core: &Core, id: Option<u64>) -> (netlogo::nlext::Folders, Vec<String>) {
    let netlogo_home = core.engine.lock().unwrap().home.clone();
    let (model, used) = match id.map(|id| -> AppResult<_> {
        let s = core.sessions()?;
        let dir = s.get(id)?.path.parent().map(Path::to_path_buf);
        Ok((dir, s.extensions_of(id)?))
    }) {
        Some(Ok(v)) => v,
        _ => (None, Vec::new()),
    };
    let folders = netlogo::nlext::Folders {
        netlogo_home,
        user: netlogo::nlext::user_dir().map(|d| d.join("extensions")),
        model,
    };
    (folders, used)
}

fn extensions_view(core: &Core, id: Option<u64>, refresh: bool) -> NetLogoExtensions {
    let (catalog, source, error) = extension_catalog(core, refresh);
    let (folders, used) = extension_folders(core, id);
    let recorded = netlogo::nlext::user_dir()
        .map(|d| netlogo::nlext::recorded_versions(&d))
        .unwrap_or_default();
    let mut extensions: Vec<NetLogoExtension> = catalog
        .into_iter()
        .map(|e| NetLogoExtension {
            found: folders.find(&e.code_name, &recorded),
            used_by_model: used.contains(&e.code_name),
            code_name: e.code_name.clone(),
            entry: Some(e),
        })
        .collect();
    // Extensions the model uses that NetLogo's list doesn't have.
    for code in &used {
        if !extensions.iter().any(|x| &x.code_name == code) {
            extensions.push(NetLogoExtension {
                code_name: code.clone(),
                entry: None,
                found: folders.find(code, &recorded),
                used_by_model: true,
            });
        }
    }
    NetLogoExtensions {
        extensions,
        source,
        error,
        user_dir: folders.user,
        model_dir: folders.model,
        netlogo_home: folders.netlogo_home,
    }
}

#[tauri::command]
pub(crate) async fn netlogo_extensions(
    core: CoreState<'_>,
    id: Option<u64>,
    refresh: bool,
) -> AppResult<NetLogoExtensions> {
    let core = core.inner().clone();
    blocking(move || Ok(extensions_view(&core, id, refresh))).await
}

/// The folder an install into `place` (`user` or `model`) goes in.
fn extension_target(core: &Core, id: Option<u64>, place: &str) -> AppResult<PathBuf> {
    let (folders, _) = extension_folders(core, id);
    match place {
        "user" => folders
            .user
            .ok_or_else(|| AppError::new("The user's NetLogo folder couldn't be found.")),
        "model" => folders
            .model
            .ok_or_else(|| AppError::new("Open a model to install into its folder.")),
        _ => Err(AppError::new(format!("Unknown place {place}"))),
    }
}

/// Downloads an extension from NetLogo's list and installs it in the user's NetLogo folder or
/// the model's folder.
#[tauri::command]
pub(crate) async fn netlogo_extension_install(
    core: CoreState<'_>,
    id: Option<u64>,
    code: String,
    place: String,
) -> AppResult<NetLogoExtensions> {
    let core = core.inner().clone();
    blocking(move || {
        let (catalog, _, _) = extension_catalog(&core, false);
        let entry = catalog
            .iter()
            .find(|e| e.code_name == code)
            .ok_or_else(|| AppError::new(format!("{code} isn't in NetLogo's list")))?;
        let target = extension_target(&core, id, &place)?;
        let bytes = netlogo::nlext::download(&netlogo::nlext::download_url(
            &netlogo::nlext::library_url(),
            entry,
        ))
        .map_err(AppError::new)?;
        netlogo::nlext::install_zip(&bytes, &code, &target).map_err(AppError::new)?;
        if place == "user"
            && let Some(dir) = netlogo::nlext::user_dir()
        {
            netlogo::nlext::record(&dir, &code, Some(&entry.version))
                .map_err(|e| AppError::new(e.to_string()))?;
        }
        // The primitive tables read before may lack the new extension's primitives.
        core.tables.lock().unwrap().clear();
        Ok(extensions_view(&core, id, false))
    })
    .await
}

#[tauri::command]
pub(crate) async fn netlogo_extension_remove(
    core: CoreState<'_>,
    id: Option<u64>,
    code: String,
    place: String,
) -> AppResult<NetLogoExtensions> {
    let core = core.inner().clone();
    blocking(move || {
        let target = extension_target(&core, id, &place)?;
        netlogo::nlext::remove(&code, &target).map_err(AppError::new)?;
        if place == "user"
            && let Some(dir) = netlogo::nlext::user_dir()
        {
            netlogo::nlext::record(&dir, &code, None).map_err(|e| AppError::new(e.to_string()))?;
        }
        core.tables.lock().unwrap().clear();
        Ok(extensions_view(&core, id, false))
    })
    .await
}

#[tauri::command]
pub(crate) async fn logos_extensions(core: CoreState<'_>) -> AppResult<logosext::LogosExtensions> {
    let core = core.inner().clone();
    blocking(move || Ok(logosext::load(&core))).await
}

#[tauri::command]
pub(crate) async fn logos_extension_add(
    core: CoreState<'_>,
    path: PathBuf,
    replace: bool,
) -> AppResult<logosext::LogosExtensions> {
    let core = core.inner().clone();
    blocking(move || logosext::add(&core, &path, replace)).await
}

#[tauri::command]
pub(crate) async fn logos_extension_remove(
    core: CoreState<'_>,
    id: String,
) -> AppResult<logosext::LogosExtensions> {
    let core = core.inner().clone();
    blocking(move || logosext::remove(&core, &id)).await
}

/// Opens a file an extension's command names, with the system's program for it.
#[tauri::command]
pub(crate) async fn logos_extension_open_file(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    id: String,
    command: String,
) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let core = core.inner().clone();
    let path = blocking(move || logosext::command_file(&core, &id, &command)).await?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::new(e.to_string()))
}
