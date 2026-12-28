//! The protocol server: reads requests, answers the engine's methods itself and hands each
//! workspace's requests to that workspace's thread ([`crate::workspace`]).

use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use logos_bridge_client::protocol::{Kind, read_frame};
use serde_json::{Value as Json, json};

use crate::outbox::{Outbox, code};
use crate::workspace::{self, Handle, Job};

/// The protocol version this server speaks (PROTOCOL.md).
pub const PROTOCOL_VERSION: u64 = 1;

/// Workspace ids start here, far from the Java bridge's (which start at 1), so a client that
/// talks to both bridges at once never sees one id twice.
pub const FIRST_WORKSPACE: u64 = 1 << 20;

/// How long to wait for workspaces to end when the server stops.
const DISPOSE_LIMIT: Duration = Duration::from_secs(2);

/// What this bridge says it is in `engine.hello`.
pub fn bridge_version() -> String {
    format!("logos-native-bridge {}", env!("CARGO_PKG_VERSION"))
}

/// Serves the protocol on these streams until the input ends or `engine.shutdown`. `log` gets
/// human-readable lines, as a bridge process's stderr does.
pub fn serve(
    input: Box<dyn Read + Send>,
    output: Box<dyn Write + Send>,
    mut log: Box<dyn Write + Send>,
) {
    let (out, writer) = Outbox::start(output);
    let mut server = Server {
        out,
        initialized: false,
        workspaces: HashMap::new(),
        next_workspace: FIRST_WORKSPACE,
    };
    let mut reader = BufReader::with_capacity(1 << 16, input);
    loop {
        let frame = match read_frame(&mut reader) {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(e) => {
                let _ = writeln!(log, "logos-native-bridge: unreadable input: {e}");
                break;
            }
        };
        if frame.kind != Kind::Json {
            continue;
        }
        let Ok(message) = serde_json::from_slice::<Json>(&frame.payload) else {
            server
                .out
                .error(None, code::PARSE_ERROR, "the request is not JSON", None);
            continue;
        };
        let id = message["id"].as_u64();
        let method = message["method"].as_str().map(str::to_owned);
        let (Some(id), Some(method)) = (id, method) else {
            server.out.error(
                id,
                code::INVALID_REQUEST,
                "a request needs an id and a method",
                None,
            );
            continue;
        };
        let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
        if !server.handle(id, &method, params) {
            break;
        }
    }
    server.dispose_all();
    drop(server);
    let _ = writer.join();
}

struct Server {
    out: Outbox,
    initialized: bool,
    workspaces: HashMap<u64, Handle>,
    next_workspace: u64,
}

impl Server {
    /// Answers or forwards one request. False when the server should stop.
    fn handle(&mut self, id: u64, method: &str, params: Json) -> bool {
        if method == "engine.hello" {
            return self.hello(id, &params);
        }
        if !self.initialized {
            self.out.error(
                Some(id),
                code::NOT_INITIALIZED,
                "the first request must be engine.hello",
                None,
            );
            return true;
        }
        match method {
            "engine.shutdown" => {
                self.dispose_all();
                self.out.result(id, json!({}));
                return false;
            }
            "engine.primitives" => self.primitives(id, &params),
            "model.convertLegacy" => self.out.error(
                Some(id),
                code::METHOD_NOT_FOUND,
                "Converting a .nlogo file needs NetLogo: the native engine has no converter. \
                 Open the model in NetLogo 7.0.4 and save it as .nlogox.",
                None,
            ),
            "workspace.open" | "workspace.openString" => {
                let ws = self.next_workspace;
                self.next_workspace += 1;
                let (tx, rx) = mpsc::channel();
                let job = Job {
                    id,
                    method: method.to_owned(),
                    params,
                };
                let handle = workspace::start(ws, job, self.out.clone(), rx, tx);
                self.workspaces.insert(ws, handle);
            }
            // An answer to a question the model's code is waiting on: not queued behind it.
            "workspace.userReply" => self.user_reply(id, &params),
            // Watch the flow's pause: the workspace's thread may be the one pausing.
            "workspace.flowPause" => self.flow_pause(id, &params),
            // The view's mouse: the workspace's thread may be in code waiting on it.
            "workspace.mouse" => self.mouse(id, &params),
            m if m.starts_with("workspace.") => self.forward(id, m, params),
            m if m.starts_with("experiment.") => self.out.error(
                Some(id),
                code::METHOD_NOT_FOUND,
                "the native engine runs experiments through Logos's own runner, not this bridge",
                None,
            ),
            other => self.out.error(
                Some(id),
                code::METHOD_NOT_FOUND,
                &format!("no method {other}"),
                None,
            ),
        }
        true
    }

    fn hello(&mut self, id: u64, params: &Json) -> bool {
        let client = params["protocolVersion"].as_u64().unwrap_or(0);
        if client != PROTOCOL_VERSION {
            self.out.error(
                Some(id),
                code::PROTOCOL_MISMATCH,
                "protocol version mismatch",
                Some(json!({ "bridge": PROTOCOL_VERSION, "client": client })),
            );
            return false;
        }
        self.initialized = true;
        let models = logos_bridge_client::find_netlogo_home("7.0.4")
            .map(|h| h.join("models").display().to_string())
            .unwrap_or_default();
        self.out.result(
            id,
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "bridgeVersion": bridge_version(),
                "netlogoVersion": null,
                "javaVersion": "",
                "javaVendor": "",
                "extensionsDirs": [],
                "modelsDir": models,
            }),
        );
        true
    }

    /// Logos's own primitive table. The extensions' tables come with the extensions.
    fn primitives(&mut self, id: u64, params: &Json) {
        let wanted: Vec<&str> = params["extensions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Json::as_str)
            .collect();
        let bundled = logos_syntax::builtin::extension_primitives();
        if let Some(missing) = wanted
            .iter()
            .find(|w| !bundled.iter().any(|p| p.extension.as_deref() == Some(**w)))
        {
            self.out.error(
                Some(id),
                code::INVALID_PARAMS,
                &format!(
                    "the native engine has no primitive table for the {missing} extension: it \
                     knows the extensions NetLogo 7.0.4 bundles, import-a and fetch"
                ),
                None,
            );
            return;
        }
        let mut table = logos_syntax::builtin::table();
        table.primitives.extend(
            bundled
                .into_iter()
                .filter(|p| p.extension.as_deref().is_some_and(|e| wanted.contains(&e))),
        );
        let mut table = match serde_json::to_value(table) {
            Ok(table) => table,
            Err(e) => {
                self.out
                    .error(Some(id), code::INTERNAL, &e.to_string(), None);
                return;
            }
        };
        // Which primitives the native engine runs: `native` on each.
        for p in table["primitives"].as_array_mut().into_iter().flatten() {
            let runs = p["name"]
                .as_str()
                .is_some_and(|n| logos_engine_native::prims::primitive(n).is_some());
            p["native"] = Json::Bool(runs);
        }
        self.out.result(id, table);
    }

    /// Gives a workspace the user's answer to one of its questions (`workspace.userReply`).
    fn user_reply(&mut self, id: u64, params: &Json) {
        let (Some(ws), Some(request)) = (params["workspace"].as_u64(), params["request"].as_u64())
        else {
            self.out.error(
                Some(id),
                code::INVALID_PARAMS,
                "the reply names no workspace or request",
                None,
            );
            return;
        };
        let Some(handle) = self.workspaces.get(&ws) else {
            self.out.error(
                Some(id),
                code::NO_SUCH_WORKSPACE,
                &format!("no workspace {ws}"),
                None,
            );
            return;
        };
        let (lock, ready) = &*handle.replies;
        lock.lock().unwrap().push((request, params.clone()));
        ready.notify_all();
        self.out.result(id, json!({}));
    }

    /// Sets a workspace's view's mouse (`workspace.mouse`), at once: `inside` (the pointer is
    /// over the view), `down` (the button is held), and `x`, `y` in world coordinates.
    fn mouse(&mut self, id: u64, params: &Json) {
        let Some(handle) = params["workspace"]
            .as_u64()
            .and_then(|ws| self.workspaces.get(&ws))
        else {
            self.out.error(
                Some(id),
                code::NO_SUCH_WORKSPACE,
                "the request names no open workspace",
                None,
            );
            return;
        };
        let inside = params["inside"].as_bool().unwrap_or(false);
        let down = params["down"].as_bool().unwrap_or(false);
        let x = params["x"].as_f64().unwrap_or(f64::NAN);
        let y = params["y"].as_f64().unwrap_or(f64::NAN);
        handle.mouse.set(down, inside, x, y);
        self.out.result(id, json!({}));
    }

    /// Sets a workspace's pause after a marker line (`workspace.flowPause`), at once.
    fn flow_pause(&mut self, id: u64, params: &Json) {
        let Some(ws) = params["workspace"].as_u64() else {
            self.out.error(
                Some(id),
                code::INVALID_PARAMS,
                "the request names no workspace",
                None,
            );
            return;
        };
        let Some(seconds) = params["seconds"].as_f64().filter(|s| *s >= 0.0) else {
            self.out.error(
                Some(id),
                code::INVALID_PARAMS,
                "seconds must be a number, 0 or more",
                None,
            );
            return;
        };
        let Some(handle) = self.workspaces.get(&ws) else {
            self.out.error(
                Some(id),
                code::NO_SUCH_WORKSPACE,
                &format!("no workspace {ws}"),
                None,
            );
            return;
        };
        handle
            .flow
            .set(seconds, params["mark"].as_str().unwrap_or_default());
        self.out.result(id, json!({}));
    }

    /// Hands a request to its workspace.
    fn forward(&mut self, id: u64, method: &str, params: Json) {
        let Some(ws) = params["workspace"].as_u64() else {
            self.out.error(
                Some(id),
                code::INVALID_PARAMS,
                "the request names no workspace",
                None,
            );
            return;
        };
        let dispose = method == "workspace.dispose";
        let Some(handle) = self.workspaces.get(&ws) else {
            self.out.error(
                Some(id),
                code::NO_SUCH_WORKSPACE,
                &format!("no workspace {ws}"),
                None,
            );
            return;
        };
        if dispose {
            handle.halt.store(true, Ordering::Relaxed);
        }
        // A pause at a marker ends now, and none starts until the workspace's thread has
        // finished what was running when the stop came (it releases the hold then).
        if dispose || method == "workspace.stop" {
            handle.flow.hold();
        }
        let job = Job {
            id,
            method: method.to_owned(),
            params,
        };
        if handle.jobs.send(job).is_err() {
            // The workspace's thread has ended: its model failed to open.
            self.workspaces.remove(&ws);
            self.out.error(
                Some(id),
                code::NO_SUCH_WORKSPACE,
                &format!("no workspace {ws}"),
                None,
            );
            return;
        }
        if dispose {
            self.workspaces.remove(&ws);
        }
    }

    /// Halts and disposes every workspace, waiting a short while for each to end.
    fn dispose_all(&mut self) {
        let deadline = Instant::now() + DISPOSE_LIMIT;
        let handles: Vec<Handle> = self.workspaces.drain().map(|(_, h)| h).collect();
        for h in &handles {
            h.halt.store(true, Ordering::Relaxed);
            h.flow.hold();
        }
        for h in handles {
            drop(h.jobs);
            while !h.thread.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            if h.thread.is_finished() {
                let _ = h.thread.join();
            }
        }
    }
}
