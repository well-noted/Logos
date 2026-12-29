//! The Logos desktop app: the Tauri host behind the front end in `app/`.
//!
//! The host owns the open models and the run bridge behind them, the settings and secrets, and the
//! local API, and answers the page through Tauri commands. Where to find things:
//!
//! - `state`: [`Core`](state::Core), the app state every command reaches, made once at startup.
//! - `commands`: every Tauri command, one module per feature, and the handler that registers them.
//! - `session`: open models and the engines that run them (NetLogo's bridge or the native engine).
//! - `netlogo`: finding NetLogo, getting it, its extensions and the names it knows.
//! - `editors`: the code-writing editors (Behavior, ecology, Equation, flowcharts) and widget edits.
//! - `workspace`: the model's folder: project, data files, Git, undo history, autosave.
//! - `place`: models made from a real place and the land data they read.
//! - `view3d`: the data the 3D views and the Landscape tab read, and the runs kept for them.
//! - `experiments`: BehaviorSpace experiments, calibration and the classroom.
//! - `notebooks`, `share`, `companion`, `assistant`, `api`: notebooks, export and publishing, the
//!   phone companion, the in-app assistant and the local API.
//!
//! The rule that keeps the host honest: it never changes what a run computes. Runs belong to the
//! engines; the host only starts them, shows their output and edits the model's files, each edit
//! one undo step in the model's history.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod assistant;
mod calllog;
mod command_use;
mod commands;
mod companion;
mod editors;
mod experiments;
mod gabm;
mod llmbridge;
mod logosext;
mod lsp;
mod netlogo;
mod notebooks;
mod place;
mod session;
mod settings;
mod share;
mod state;
mod terminal;
mod update;
mod values;
mod view3d;
mod workspace;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value as Json;
use tauri::{App, AppHandle, Emitter, Manager, RunEvent, WindowEvent};

use companion::source::{CompanionSource, PhoneTurns};
use session::Emit;
use state::Core;

/// mimalloc, for the native engine's many small, short-lived blocks (agentsets, lists), which
/// Windows' heap is slow to hand out and take back.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Set once the main window has been asked to close: the page saves what is still waiting
/// (answers typed a moment ago) and then closes it.
static CLOSING: AtomicBool = AtomicBool::new(false);

/// How long the page has to save before the window closes anyway.
const CLOSE_WAIT: Duration = Duration::from_secs(3);

fn main() {
    // Started again as the reader helper: read one file and exit, before any
    // window, plugin or other instance check.
    logos_readers::helper::serve_if_asked();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            setup(app);
            Ok(())
        })
        .invoke_handler(commands::handler())
        .build(tauri::generate_context!())
        .expect("start Logos");
    let code = app.run_return(|handle, event| match &event {
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::CloseRequested { api, .. },
            ..
        } if label == "main" && !CLOSING.swap(true, Ordering::SeqCst) => {
            api.prevent_close();
            close_main_window(handle);
        }
        RunEvent::Exit => {
            if let Some(core) = handle.try_state::<Arc<Core>>() {
                shut_down(&core);
            }
        }
        _ => {}
    });
    // The bridge's stdin closes when its last reference goes; it exits within 2 s.
    std::process::exit(code);
}

/// Makes the app's state and starts what runs beside the window: the local API, the companion
/// (off until the user turns it on), the file watcher and the engine.
fn setup(app: &mut App) {
    // `LOGOS_APP_DATA_DIR` keeps settings, recent files and chats apart from the
    // user's, for a run that must not touch them (the README's pictures).
    let dir = std::env::var_os("LOGOS_APP_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| app.path().app_data_dir().ok())
        .unwrap_or_else(|| std::env::temp_dir().join("logos"));
    let handle = app.handle().clone();
    // The companion's phones follow some of the app's events (`companion::Hub`).
    let hub = Arc::new(companion::Hub::default());
    let to_phones = hub.clone();
    let emit: Emit = Arc::new(move |name: &str, payload: Json| {
        to_phones.publish(name, &payload);
        let _ = handle.emit(name, payload);
    });
    let core = Arc::new(Core::new(dir.clone(), emit));
    let layer = api::new_layer(core.clone());
    *core.layer.lock().unwrap() = Some(layer.clone());
    match api::start(core.clone(), layer) {
        Ok(server) => *core.api.lock().unwrap() = Some(server),
        Err(e) => eprintln!("logos: the local API didn't start: {e}"),
    }
    let devices = core.settings.lock().unwrap().companion_devices.clone();
    *core.companion.lock().unwrap() = Some(companion::Companion::new(
        Arc::new(CompanionSource(
            Arc::downgrade(&core),
            PhoneTurns::default(),
        )),
        devices,
        hub,
        dir,
        companion::addresses,
    ));
    app.manage(core.clone());
    // Looking for a newer Logos: once soon after start, then daily, unless turned off.
    app.manage(update::Updater::default());
    // Install and restart: the updater plugin, only when tauri.conf.json carries the public key
    // (`update::register_plugin`); without one, Logos starts as before and links to the page.
    update::register_plugin(app.handle());
    update::start(app.handle().clone(), core.clone());
    #[cfg(feature = "pgo-train")]
    pgo_train(app.handle());
    // Logos IDE extensions' templates join the analysis catalog.
    logosext::load(&core);
    let watcher = core.clone();
    std::thread::spawn(move || watcher.watch());
    std::thread::spawn(move || core.start_engine());
}

/// Closing the window first lets the page save what is waiting: the page closes the window
/// itself (`app_close`), or the window closes after [`CLOSE_WAIT`].
fn close_main_window(handle: &AppHandle) {
    let _ = handle.emit("app-closing", ());
    let h = handle.clone();
    std::thread::spawn(move || {
        std::thread::sleep(CLOSE_WAIT);
        if let Some(w) = h.get_webview_window("main") {
            let _ = w.destroy();
        }
    });
}

/// What the app stops on its way out: proposals still waiting are dropped, the local API's
/// server stops, and the open models shut their engines down.
fn shut_down(core: &Core) {
    for model in core.proposals.models() {
        assistant::drop_proposals(core, &model, "Logos closed");
    }
    // The server and the core refer to each other, so it is stopped here.
    if let Some(mut server) = core.api.lock().unwrap().take() {
        server.stop();
    }
    if let Some(s) = core.sessions.lock().unwrap().take() {
        s.shutdown();
    }
}

/// Training build only (`pgo-train`): runs the script named by `LOGOS_PGO_DRIVER` in the main
/// window once its page has had time to load. The script calls the app's own host commands.
#[cfg(feature = "pgo-train")]
fn pgo_train(handle: &AppHandle) {
    let Some(path) = std::env::var_os("LOGOS_PGO_DRIVER") else {
        return;
    };
    let script = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("logos: cannot read {}: {e}", PathBuf::from(path).display());
            return;
        }
    };
    let h = handle.clone();
    std::thread::spawn(move || {
        for _ in 0..600 {
            if let Some(w) = h.get_webview_window("main") {
                std::thread::sleep(Duration::from_secs(8));
                let _ = w.eval(&script);
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}
