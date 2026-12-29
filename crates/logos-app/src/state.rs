//! The app's shared state: [`Core`], which every command reaches through Tauri's managed state
//! ([`CoreState`]), and the small helpers commands share to find an open model and to run slow
//! work off the main thread ([`blocking`]).
//!
//! `Core` owns the settings, the open models (`session::Sessions`), the engine's status, the
//! language server, the capability layer the local API and the assistant share, and the
//! experiment, calibration, notebook and terminal registries. It is made once in `main` and lives
//! as long as the app.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use logos_bridge_client::Bridge;
use serde::Serialize;
use serde_json::{Value as Json, json};
use tauri::State;

use crate::api;
use crate::assistant;
use crate::companion;
use crate::experiments;
use crate::gabm;
use crate::lsp;
use crate::netlogo;
use crate::notebooks;
use crate::session::{self, AppError, AppResult, Emit, Sessions};
use crate::settings::{self, Settings, Store};
use crate::share;
use crate::terminal;
use crate::view3d;
use crate::workspace;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    /// `searching`, `notFound`, `starting`, `ready` or `failed`.
    pub state: String,
    pub installs: Vec<netlogo::engine::Install>,
    pub home: Option<PathBuf>,
    pub version: Option<String>,
    /// `engine.hello`, when the bridge is ready.
    pub hello: Option<Json>,
    pub error: Option<String>,
    /// The bridge's last log lines, when it failed.
    pub log: Option<String>,
}

pub(crate) struct Core {
    pub(crate) store: Store,
    pub(crate) lsp: Mutex<Option<Arc<lsp::LspProxy>>>,
    /// The passphrase of the encrypted secrets file, when there is no credential store and the
    /// user typed it in this session. Kept in memory only.
    pub(crate) passphrase: Mutex<Option<String>>,
    pub(crate) studies: Arc<experiments::Studies>,
    pub(crate) calibrations: Arc<experiments::calibrate::Calibrations>,
    pub(crate) notebooks: Arc<notebooks::Notebooks>,
    pub(crate) terminals: Arc<terminal::Terminals>,
    /// The engine's bridge configuration, for the bridges experiments start.
    pub(crate) bridge_config: Mutex<Option<logos_bridge_client::BridgeConfig>>,
    pub(crate) settings: Mutex<Settings>,
    pub(crate) engine: Mutex<EngineStatus>,
    pub(crate) sessions: Mutex<Option<Arc<Sessions>>>,
    /// The primitive table's names, read once (highlighting).
    pub(crate) language: Mutex<Option<netlogo::language::LanguageNames>>,
    /// NetLogo's primitive table for each list of extensions, read when first needed (the Model
    /// panel's reporter return types).
    pub(crate) tables: Mutex<std::collections::HashMap<Vec<String>, Arc<logos_syntax::Language>>>,
    pub(crate) autosaves: workspace::recovery::Autosaves,
    /// Models opened with an autosaved copy the user hasn't restored or discarded yet; their
    /// copies are kept until then.
    pub(crate) pending_recovery: Mutex<std::collections::HashSet<PathBuf>>,
    /// The shared capability layer used by the local API and the in-app assistant.
    pub(crate) layer: Mutex<Option<Arc<logos_capabilities::Layer>>>,
    /// The in-app assistant's per-project conversations in the app data folder.
    pub(crate) assistant: assistant::AssistantStore,
    /// The local API service; stopped when the app exits, which removes its
    /// connection file.
    pub(crate) api: Mutex<Option<logos_api::Server>>,
    /// Approval cards waiting for the user.
    pub(crate) approvals: Arc<api::Approvals>,
    /// Concept chart edits the assistant or a client proposed, waiting on the Flowchart's
    /// canvas for the user. Kept in memory only.
    pub(crate) proposals: logos_capabilities::proposals::ProposalStore,
    /// The chart each model's Flowchart last read by name (`flow_read`), which the assistant's
    /// chart turns are about; the main chart when a model has none here.
    pub(crate) shown_charts: Mutex<std::collections::HashMap<u64, String>>,
    /// Each model's view frames on their way to the page, at most a few at once
    /// (`framepace`); the page acknowledges each with `model_frame_ack`.
    pub(crate) frame_pacers:
        Mutex<std::collections::HashMap<u64, Arc<view3d::framepace::FramePacer>>>,
    /// The recording proxy in front of the run bridge, while GABM features are on.
    pub(crate) llm_proxy: Mutex<Option<logos_llm::Proxy>>,
    /// The model that last started a command or run: its calls are stored with it.
    pub(crate) llm_owner: Arc<Mutex<Option<PathBuf>>>,
    /// The mobile companion, made once the core exists.
    pub(crate) companion: Mutex<Option<Arc<companion::Companion>>>,
    pub(crate) emit: Emit,
}

impl Core {
    /// The app's state, with its settings and other files in `dir`, before NetLogo is found.
    pub(crate) fn new(dir: PathBuf, emit: Emit) -> Core {
        let dir_for_autosave = dir.join("autosave");
        let assistant = assistant::AssistantStore::new(dir.clone());
        let store = Store::new(dir);
        let settings = store.load();
        Core {
            store,
            settings: Mutex::new(settings),
            engine: Mutex::new(EngineStatus {
                state: "searching".into(),
                ..EngineStatus::default()
            }),
            sessions: Mutex::new(None),
            language: Mutex::new(None),
            tables: Mutex::default(),
            lsp: Mutex::new(None),
            passphrase: Mutex::new(None),
            studies: Arc::new(experiments::Studies::default()),
            calibrations: Arc::new(experiments::calibrate::Calibrations::default()),
            notebooks: Arc::new(notebooks::Notebooks::default()),
            terminals: Arc::new(terminal::Terminals::default()),
            bridge_config: Mutex::new(None),
            autosaves: workspace::recovery::Autosaves::new(dir_for_autosave),
            pending_recovery: Mutex::new(Default::default()),
            layer: Mutex::new(None),
            assistant,
            api: Mutex::new(None),
            approvals: Arc::default(),
            proposals: logos_capabilities::proposals::ProposalStore::new(),
            shown_charts: Mutex::default(),
            frame_pacers: Mutex::default(),
            llm_proxy: Mutex::new(None),
            llm_owner: Arc::default(),
            companion: Mutex::new(None),
            emit,
        }
    }

    /// The primitive table for a list of extensions: NetLogo's, read from the run bridge when
    /// first needed and kept. When NetLogo's can't be had, code without extensions gets
    /// Logos's own, which has no extensions' primitives; it isn't kept, so NetLogo's
    /// takes its place once NetLogo is running.
    pub(crate) fn language_table(
        &self,
        extensions: &[String],
    ) -> Option<Arc<logos_syntax::Language>> {
        if let Some(t) = self.tables.lock().unwrap().get(extensions) {
            return Some(t.clone());
        }
        let netlogo = self.sessions().ok().and_then(|sessions| {
            let names: Vec<&str> = extensions.iter().map(String::as_str).collect();
            let t = sessions.bridge().primitives(&names).ok()?;
            logos_syntax::Language::from_table(&t).ok().map(Arc::new)
        });
        let Some(t) = netlogo else {
            return extensions.is_empty().then(logos_syntax::builtin::language);
        };
        self.tables
            .lock()
            .unwrap()
            .insert(extensions.to_vec(), t.clone());
        Some(t)
    }

    pub(crate) fn sessions(&self) -> AppResult<Arc<Sessions>> {
        self.sessions.lock().unwrap().clone().ok_or_else(|| {
            AppError::new("NetLogo isn't running yet. Check the engine on the start screen.")
        })
    }

    /// Copies unsaved models to the app data folder, and removes the copies of models that
    /// have none.
    pub(crate) fn autosave(&self) {
        let Some(sessions) = self.sessions.lock().unwrap().clone() else {
            return;
        };
        let pending = self.pending_recovery.lock().unwrap().clone();
        for (path, text, dirty) in sessions.texts() {
            if dirty {
                if let Err(e) = self.autosaves.write(&path, &text) {
                    eprintln!("autosave of {} failed: {e}", path.display());
                }
            } else if !pending.contains(&path) {
                self.autosaves.remove(&path);
            }
        }
    }

    /// Every second: models changed on disk by other programs; every 30 seconds:
    /// autosave.
    pub(crate) fn watch(self: Arc<Self>) {
        let mut n = 0u32;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            n += 1;
            let sessions = self.sessions.lock().unwrap().clone();
            if let Some(sessions) = sessions {
                for change in sessions.disk_changes() {
                    (self.emit)(
                        "disk-change",
                        serde_json::to_value(&change).unwrap_or_default(),
                    );
                }
            }
            if n.is_multiple_of(30) {
                self.autosave();
            }
        }
    }

    pub(crate) fn set_engine(&self, status: EngineStatus) {
        (self.emit)("engine", serde_json::to_value(&status).unwrap_or_default());
        *self.engine.lock().unwrap() = status;
    }

    /// Starts the engines: the native engine's bridge, which runs in this process and needs
    /// neither NetLogo nor Java, and NetLogo's run bridge when the Engine setting
    /// is NetLogo. With the native setting, NetLogo's bridge starts only when a model needs it
    /// ([`Core::start_netlogo`]). Called at startup and when the user picks a different
    /// install. With models open, their sessions stay and each model stays on the bridge it
    /// is on ([`Sessions::prepare_restart`]).
    pub(crate) fn start_engine(self: &Arc<Self>) {
        *self.language.lock().unwrap() = None;
        self.tables.lock().unwrap().clear();
        let kept = {
            let mut sessions = self.sessions.lock().unwrap();
            match sessions.clone().filter(|s| s.has_models()) {
                Some(kept) => Some(kept),
                None => {
                    if let Some(old) = sessions.take() {
                        old.shutdown();
                    }
                    None
                }
            }
        };
        if let Some(kept) = &kept {
            kept.prepare_restart();
        }
        let native = match &kept {
            Some(kept) => kept.native_bridge(),
            None => match logos_native_bridge::start() {
                Ok(bridge) => Arc::new(bridge),
                Err(e) => {
                    self.set_engine(EngineStatus {
                        state: "failed".into(),
                        error: Some(format!("The native engine didn't start: {e}")),
                        ..EngineStatus::default()
                    });
                    return;
                }
            },
        };
        let (installs, chosen) = self.netlogo_install();
        let base = EngineStatus {
            installs: installs.clone(),
            home: chosen.as_ref().map(|i| i.path.clone()),
            version: chosen.as_ref().map(|i| i.version.clone()),
            ..EngineStatus::default()
        };
        let native_setting =
            self.settings.lock().unwrap().engine_kind() == Some(logos_project::EngineKind::Native);
        let mut hello = serde_json::to_value(native.hello()).ok();
        let mut netlogo = None;
        if !native_setting {
            let Some(install) = chosen.clone() else {
                self.set_engine(EngineStatus {
                    state: "notFound".into(),
                    installs,
                    ..EngineStatus::default()
                });
                return;
            };
            self.set_engine(EngineStatus {
                state: "starting".into(),
                ..base.clone()
            });
            match self.spawn_netlogo(&install) {
                Ok(bridge) => {
                    hello = serde_json::to_value(bridge.hello()).ok();
                    netlogo = Some(bridge);
                }
                Err((error, log)) => {
                    self.set_engine(EngineStatus {
                        state: "failed".into(),
                        error: Some(error),
                        log,
                        ..base
                    });
                    return;
                }
            }
        }
        let weak = Arc::downgrade(self);
        let choose: session::ChooseEngine = Arc::new(move |path: &Path| {
            // The model's project decides first, then the setting.
            let project = path
                .parent()
                .and_then(|d| logos_project::Project::open(d).ok())
                .and_then(|p| p.engine_kind().ok().flatten());
            project.unwrap_or_else(|| {
                weak.upgrade()
                    .and_then(|core| core.settings.lock().unwrap().engine_kind())
                    .unwrap_or_default()
            })
        });
        let weak = Arc::downgrade(self);
        let start_netlogo: session::StartNetLogo = Arc::new(move || {
            let core = weak.upgrade().ok_or("the app is closing")?;
            core.start_netlogo()
        });
        let sessions = match kept {
            Some(kept) => {
                if let Some(bridge) = netlogo {
                    kept.use_netlogo(bridge);
                }
                kept
            }
            None => Sessions::new(native, netlogo, choose, start_netlogo, self.emit.clone()),
        };
        sessions.set_llm_owner(self.llm_owner.clone());
        let weak = Arc::downgrade(self);
        sessions.set_native_options(Arc::new(move |path: &Path| {
            // The model's project decides first, then the Settings.
            let project = path
                .parent()
                .and_then(|d| logos_project::Project::open(d).ok());
            let core = weak.upgrade();
            let saved = core.as_ref().map(|c| c.store.load());
            let parallel = project
                .as_ref()
                .and_then(|p| p.engine_parallel().ok().flatten())
                .or(saved.as_ref().and_then(|s| s.parallel()))
                .unwrap_or_default();
            let gpu = project
                .as_ref()
                .and_then(|p| p.engine_gpu().ok().flatten())
                .or(saved.as_ref().and_then(|s| s.gpu()))
                .unwrap_or(false);
            let jit = project
                .as_ref()
                .and_then(|p| p.engine_jit().ok().flatten())
                .or(saved.as_ref().and_then(|s| s.jit()))
                .unwrap_or_else(logos_experiment::native::jit_default);
            let netlogo_let_quirk = saved
                .as_ref()
                .and_then(|s| s.netlogo_let_quirk())
                .unwrap_or(true);
            let mut python = settings::python_setting(
                assistant::confirmations().as_deref(),
                path.parent(),
                saved.as_ref().and_then(|s| s.python()),
            );
            if let Some(s) = &saved {
                python.env.extend(s.llm_limit_env());
            }
            (
                parallel.as_str().to_owned(),
                gpu,
                jit,
                netlogo_let_quirk,
                python,
            )
        }));
        // Whether a model whose native run stopped can reopen on NetLogo.
        let weak = Arc::downgrade(self);
        sessions.set_netlogo_found(Arc::new(move || {
            weak.upgrade()
                .is_some_and(|core| core.netlogo_install().1.is_some())
                && netlogo::engine::bridge_jar().is_some()
        }));
        *self.sessions.lock().unwrap() = Some(sessions.clone());
        // The language server checks code in its own NetLogo bridge, capped so that
        // both bridges fit beside each other. With the native setting it starts none, and
        // checks with Logos's own primitive table.
        let check = chosen.filter(|_| !native_setting).map(|install| {
            let mut check = netlogo::engine::run_config(
                &install.path,
                &install.version,
                netlogo::engine::bridge_jar().unwrap_or_default(),
                CHECK_BRIDGE_HEAP_MB,
            );
            check.java = self
                .bridge_config
                .lock()
                .unwrap()
                .as_ref()
                .and_then(|c| c.java.clone());
            check
        });
        let emit = self.emit.clone();
        let s2 = sessions.clone();
        let apply: Arc<dyn Fn(lsp::OutsideEdits, String) -> bool + Send + Sync> =
            Arc::new(move |edits: lsp::OutsideEdits, server_text: String| {
                let Some(path) = edits.first().map(|e| e.0.clone()) else {
                    return false;
                };
                let edits = edits.into_iter().map(|(_, r, t)| (r, t)).collect();
                match s2.apply_outside_edits(&path, &server_text, edits) {
                    Some((id, _)) => {
                        emit("model-widgets", json!({ "model": id }));
                        true
                    }
                    None => false,
                }
            });
        *self.lsp.lock().unwrap() = Some(lsp::LspProxy::start(check, self.emit.clone(), apply));
        self.set_engine(EngineStatus {
            state: "ready".into(),
            hello,
            ..base
        });
    }

    /// The NetLogo installs found, and the one to use: the saved one when it is the version
    /// Logos needs, else the best found.
    pub(crate) fn netlogo_install(
        &self,
    ) -> (
        Vec<netlogo::engine::Install>,
        Option<netlogo::engine::Install>,
    ) {
        let saved = self.settings.lock().unwrap().netlogo_home.clone();
        let installs = netlogo::engine::find_installs(saved.as_deref());
        let chosen = saved
            .as_ref()
            .and_then(|s| installs.iter().find(|i| &i.path == s))
            .filter(|i| i.version == netlogo::engine::NETLOGO_VERSION)
            .or_else(|| netlogo::engine::choose(&installs))
            .cloned();
        (installs, chosen)
    }

    /// Starts NetLogo's run bridge on `install`, with the proxy for models' language model
    /// calls. The error is the message to show, and the bridge's last log lines.
    pub(crate) fn spawn_netlogo(
        self: &Arc<Self>,
        install: &netlogo::engine::Install,
    ) -> Result<Arc<Bridge>, (String, Option<String>)> {
        let jar = logos_bridge_client::locate_bridge_jar().map_err(|e| (e.to_string(), None))?;
        let config = netlogo::engine::run_config(&install.path, &install.version, jar, 0);
        *self.bridge_config.lock().unwrap() = Some(config.clone());
        // Models' language model calls go through a proxy that adds the keys.
        *self.llm_proxy.lock().unwrap() = None;
        let mut run_config = config.clone();
        if let Some((proxy, env)) = gabm::start(self, self.llm_owner.clone()) {
            run_config.env.extend(
                env.into_iter()
                    .map(|(k, v)| (k, logos_bridge_client::EnvValue(v))),
            );
            *self.llm_proxy.lock().unwrap() = Some(proxy);
        }
        Bridge::spawn(&run_config).map(Arc::new).map_err(|e| {
            let log = match &e {
                logos_bridge_client::ClientError::Closed { stderr } => Some(stderr.clone()),
                _ => None,
            };
            (e.to_string(), log)
        })
    }

    /// NetLogo's bridge configuration for runs that start bridges of their own: the run
    /// bridge's when it is running, else one for the install found; `None` without NetLogo.
    pub(crate) fn netlogo_config(&self) -> Option<logos_bridge_client::BridgeConfig> {
        if let Some(c) = self.bridge_config.lock().unwrap().clone() {
            return Some(c);
        }
        let (_, chosen) = self.netlogo_install();
        let install = chosen?;
        let jar = netlogo::engine::bridge_jar()?;
        Some(netlogo::engine::run_config(
            &install.path,
            &install.version,
            jar,
            0,
        ))
    }

    /// Starts NetLogo's run bridge when a model needs it and the Engine setting is native.
    pub(crate) fn start_netlogo(self: &Arc<Self>) -> Result<Arc<Bridge>, String> {
        let (_, chosen) = self.netlogo_install();
        let install = chosen.ok_or_else(|| {
            format!(
                "NetLogo {} was not found; install it, or choose its folder on the start \
                 screen",
                netlogo::engine::NETLOGO_VERSION
            )
        })?;
        self.spawn_netlogo(&install).map_err(|(error, _)| error)
    }

    pub(crate) fn save_settings(&self) {
        let s = self.settings.lock().unwrap().clone();
        let _ = self.store.save(&s);
    }
}

pub(crate) type CoreState<'a> = State<'a, Arc<Core>>;

/// Heap limit of the language server's check bridge. It compiles code and never runs models.
const CHECK_BRIDGE_HEAP_MB: u32 = 1024;

/// Runs blocking work off the main thread.
pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::new(e.to_string()))?
}

/// The folder of an open model.
pub(crate) fn model_dir(core: &Core, id: u64) -> AppResult<PathBuf> {
    model_path(core, id)?
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| AppError::new("the model has no folder"))
}

pub(crate) fn model_path(core: &Core, id: u64) -> AppResult<PathBuf> {
    Ok(core.sessions()?.get(id)?.path.clone())
}

impl Core {
    /// Whether a run would get a value for a key (credential store or environment); never the
    /// value.
    pub(crate) fn key_set(&self, name: &str) -> bool {
        let passphrase = self.passphrase.lock().unwrap().clone();
        workspace::project::open_store(passphrase.as_deref())
            .ok()
            .and_then(|store| logos_secrets::resolve(store.as_ref(), None, &[name.to_owned()]).ok())
            .is_some_and(|found| found.contains_key(name))
    }
}

/// The chart the Flowchart of model `id` last read, for the assistant.
pub(crate) fn shown_chart(core: &Core, id: u64) -> Option<String> {
    core.shown_charts.lock().unwrap().get(&id).cloned()
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The ODD elements drafted from the open model, its data files and its experiments.
pub(crate) fn odd_draft(core: &Core, id: u64) -> AppResult<Vec<share::odd::Element>> {
    let s = core.sessions()?;
    let path = s.get(id)?.path.clone();
    let text = s.text_of(&path).unwrap_or_default();
    let model =
        logos_nlogox::Nlogox::parse(text.clone()).map_err(|e| AppError::new(e.to_string()))?;
    let experiments: Vec<(String, Vec<String>)> = experiments::list(&path, &text)?
        .into_iter()
        .map(|e| (e.name, e.metrics))
        .collect();
    // The includes, data files and project files are read from beside the model; the model's
    // own text is the open one, with its unsaved edits.
    let gathered = logos_project::odd_draft::gather(&path, &model);
    Ok(share::odd::draft(&model, &gathered, &experiments))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value as Json;
    use std::sync::Arc;

    /// The app without NetLogo: no run bridge, so no table from NetLogo.
    fn without_netlogo() -> (Core, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let core = Core::new(dir.path().to_owned(), Arc::new(|_: &str, _: Json| {}));
        (core, dir)
    }

    /// The reporters of the Model panel's outline and their return types, which only a
    /// primitive table tells for `count turtles + 1`.
    fn returns(core: &Core, code: &str) -> Vec<(String, Option<String>)> {
        logos_capabilities::outline::outline(code, &|e| core.language_table(e))
            .into_iter()
            .filter(|e| e.kind == "reporter")
            .map(|e| (e.name, e.returns))
            .collect()
    }

    #[test]
    fn without_netlogo_code_without_extensions_uses_logos_own_table() {
        let (core, _dir) = without_netlogo();
        let t = core.language_table(&[]).expect("Logos's own table");
        assert!(Arc::ptr_eq(&t, &logos_syntax::builtin::language()));
        // It isn't kept, so NetLogo's table takes its place once NetLogo is running.
        assert!(core.tables.lock().unwrap().is_empty());
        let code = "to-report n report count turtles + 1 end\n";
        assert_eq!(returns(&core, code), [("n".into(), Some("number".into()))]);
    }

    #[test]
    fn without_netlogo_code_with_extensions_has_no_table() {
        let (core, _dir) = without_netlogo();
        assert!(core.language_table(&["gis".into()]).is_none());
        let code = "extensions [ gis ]\nto-report n report count turtles + 1 end\n";
        assert_eq!(returns(&core, code), [("n".into(), None)]);
    }

    /// A native core with a saved copy of Fire open, and an edit to its Info not yet saved.
    fn edited_model() -> (Arc<Core>, tempfile::TempDir, u64, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::new(
            dir.path().join("data"),
            Arc::new(|_: &str, _: Json| {}),
        ));
        core.settings
            .lock()
            .unwrap()
            .other
            .insert("engine".into(), serde_json::json!("native"));
        core.start_engine();
        let fire = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox");
        let model = dir.path().join("Fire.nlogox");
        std::fs::copy(fire, &model).unwrap();
        let sessions = core.sessions().unwrap();
        let id = sessions.open(&model).unwrap().id;
        sessions.set_info(id, "An edit not yet saved.").unwrap();
        (core, dir, id, model)
    }

    /// The edit is saved under the id the page holds, and the model still runs.
    fn assert_kept(core: &Core, id: u64, model: &std::path::Path) {
        let sessions = core.sessions().unwrap();
        sessions.command(id, "setup").unwrap();
        sessions.save(id).unwrap();
        let text = std::fs::read_to_string(model).unwrap();
        assert!(text.contains("An edit not yet saved."));
    }

    #[test]
    fn a_restart_of_the_engine_keeps_the_open_model() {
        let (core, _dir, id, model) = edited_model();
        core.start_engine();
        assert_kept(&core, id, &model);
        // A model opened afterwards doesn't take the number of the one kept.
        let other = model.with_file_name("Other.nlogox");
        std::fs::copy(&model, &other).unwrap();
        let second = core.sessions().unwrap().open(&other).unwrap().id;
        assert_ne!(second, id);
    }

    #[test]
    fn a_restart_on_netlogo_keeps_the_open_model() {
        let (core, _dir, id, model) = edited_model();
        core.settings.lock().unwrap().other.remove("engine");
        // Whether NetLogo starts here or isn't found, the open model stays.
        core.start_engine();
        assert_kept(&core, id, &model);
    }
}
