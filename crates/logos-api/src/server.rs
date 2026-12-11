//! The server: accepts WebSocket connections on `127.0.0.1`, checks `logos.hello`, and calls
//! the capability layer for each request.

use std::collections::HashMap;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use logos_capabilities::{Actor, Channel, Layer, Permissions};
use serde::Serialize;
use serde_json::Value;
use tungstenite::handshake::server::{ErrorResponse, Request as HttpRequest, Response};
use tungstenite::{Message, WebSocket};

use crate::connection::{self, Connection, same_token};
use crate::protocol::{Hello, Request, RpcError, Welcome, code, response};

/// Whether a client may open a session, and what it may do: called for each `logos.hello`
/// with a good token. The app asks the user the first time a client uses a project; the
/// error's text is the refusal the client gets.
pub type Admit = Box<dyn Fn(&Hello) -> Result<Permissions, String> + Send + Sync>;

pub struct Config {
    /// `app` or `serve`.
    pub host: String,
    /// The folder connection files go in.
    pub connection_dir: PathBuf,
    /// For `logos serve`, the folder it serves; sessions are limited to it.
    pub folder: Option<PathBuf>,
    pub admit: Admit,
    /// Called when a client connects or disconnects, for the status bar.
    pub on_change: Option<Box<dyn Fn() + Send + Sync>>,
}

/// A connected client, for the status bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientInfo {
    pub session: u64,
    pub client: String,
    /// `api` or `mcp`.
    pub channel: String,
    pub project: Option<PathBuf>,
    /// Milliseconds since 1970-01-01 UTC.
    pub since_ms: u64,
    /// The id of the local agent whose key it gave, if any.
    pub local: Option<String>,
}

pub struct Server {
    addr: SocketAddr,
    token: String,
    file: PathBuf,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
    shared: Arc<Shared>,
}

struct Shared {
    layer: Arc<Layer>,
    token: String,
    host: String,
    folder: Option<PathBuf>,
    admit: Admit,
    on_change: Option<Box<dyn Fn() + Send + Sync>>,
    stop: Arc<AtomicBool>,
    /// Open sessions with a handle on their socket, to disconnect them.
    clients: Mutex<HashMap<u64, (ClientInfo, TcpStream)>>,
}

impl Shared {
    fn changed(&self) {
        if let Some(f) = &self.on_change {
            f();
        }
    }

    fn forget(&self, session: u64) {
        let gone = self.clients.lock().unwrap().remove(&session).is_some();
        self.layer.close_session(session);
        if gone {
            self.changed();
        }
    }
}

impl Server {
    /// Starts serving `layer` on a free port of `127.0.0.1` and writes the connection file.
    pub fn start(layer: Arc<Layer>, config: Config) -> std::io::Result<Server> {
        // Only the loopback address: nothing on the network can connect.
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let addr = listener.local_addr()?;
        let token = connection::new_token();
        connection::prune(&config.connection_dir);
        let file = connection::write(
            &config.connection_dir,
            &Connection {
                protocol: crate::PROTOCOL,
                host: config.host.clone(),
                port: addr.port(),
                token: token.clone(),
                pid: std::process::id(),
                folder: config.folder.clone(),
            },
        )?;
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared {
            layer,
            token: token.clone(),
            host: config.host,
            folder: config.folder,
            admit: config.admit,
            on_change: config.on_change,
            stop: stop.clone(),
            clients: Mutex::new(HashMap::new()),
        });
        let accepting = shared.clone();
        let accept = std::thread::Builder::new()
            .name("logos-api-accept".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if accepting.stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let shared = accepting.clone();
                    let _ = std::thread::Builder::new()
                        .name("logos-api-connection".into())
                        .spawn(move || serve_connection(&shared, stream));
                }
            })?;
        Ok(Server {
            addr,
            token,
            file,
            stop,
            accept: Some(accept),
            shared,
        })
    }

    /// The clients with an open session.
    pub fn clients(&self) -> Vec<ClientInfo> {
        let mut v: Vec<ClientInfo> = self
            .shared
            .clients
            .lock()
            .unwrap()
            .values()
            .map(|(i, _)| i.clone())
            .collect();
        v.sort_by_key(|c| c.session);
        v
    }

    /// Ends a client's session and closes its connection.
    pub fn disconnect(&self, session: u64) -> bool {
        let entry = self.shared.clients.lock().unwrap().remove(&session);
        let Some((_, stream)) = entry else {
            return false;
        };
        // The connection's thread wakes from its read and ends.
        let _ = stream.shutdown(Shutdown::Both);
        self.shared.layer.close_session(session);
        self.shared.changed();
        true
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn connection_file(&self) -> &Path {
        &self.file
    }

    /// Stops accepting connections and removes the connection file. Connections already open
    /// end when their clients close them.
    pub fn stop(&mut self) {
        if self.stop.swap(true, Ordering::Relaxed) {
            return;
        }
        let _ = std::fs::remove_file(&self.file);
        // Wake the accept loop so it sees the flag.
        let _ = TcpStream::connect(self.addr);
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Refuses handshakes from web pages: a browser sends an `Origin` header, and a page on any
/// site could otherwise open a socket to a local port. Logos's clients don't send one.
#[allow(clippy::result_large_err)]
fn check_handshake(req: &HttpRequest, resp: Response) -> Result<Response, ErrorResponse> {
    if req.headers().contains_key("origin") {
        let mut r = ErrorResponse::new(Some("connections from web pages are refused".into()));
        *r.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
        return Err(r);
    }
    Ok(resp)
}

fn serve_connection(shared: &Shared, stream: TcpStream) {
    if shared.stop.load(Ordering::Relaxed) {
        return;
    }
    // A handle on the socket, so the session can be disconnected from the app.
    let Ok(socket) = stream.try_clone() else {
        return;
    };
    let Ok(mut ws) = tungstenite::accept_hdr(stream, check_handshake) else {
        return;
    };
    let mut session: Option<u64> = None;
    loop {
        let msg = match ws.read() {
            Ok(m) => m,
            Err(_) => break,
        };
        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Close(_) => break,
            // Pings are answered by tungstenite; binary frames aren't part of the protocol.
            Message::Binary(_) => {
                let _ = send(
                    &mut ws,
                    response(
                        Value::Null,
                        Err(RpcError::new(code::INVALID_REQUEST, "send text frames")),
                    ),
                );
                continue;
            }
            _ => continue,
        };
        let reply = handle(shared, &mut session, &socket, &text);
        if let Some(reply) = reply
            && send(&mut ws, reply).is_err()
        {
            break;
        }
    }
    if let Some(s) = session {
        shared.forget(s);
    }
}

fn send(ws: &mut WebSocket<TcpStream>, v: Value) -> tungstenite::Result<()> {
    ws.send(Message::text(v.to_string()))
}

/// The response to one message, or `None` for a notification.
fn handle(
    shared: &Shared,
    session: &mut Option<u64>,
    socket: &TcpStream,
    text: &str,
) -> Option<Value> {
    let req: Request = match serde_json::from_str::<Value>(text) {
        Err(e) => {
            return Some(response(
                Value::Null,
                Err(RpcError::new(code::PARSE_ERROR, e.to_string())),
            ));
        }
        Ok(v) => match serde_json::from_value(v) {
            Ok(r) => r,
            Err(e) => {
                return Some(response(
                    Value::Null,
                    Err(RpcError::new(code::INVALID_REQUEST, e.to_string())),
                ));
            }
        },
    };
    let result = if req.jsonrpc != "2.0" {
        Err(RpcError::new(
            code::INVALID_REQUEST,
            "jsonrpc must be \"2.0\"",
        ))
    } else if req.method == "logos.hello" {
        hello(shared, session, socket, req.params)
    } else {
        match session {
            None => Err(RpcError::new(
                code::UNAUTHORIZED,
                "call logos.hello with the token first",
            )),
            Some(s) => shared
                .layer
                .call(*s, &req.method, req.params)
                .map_err(RpcError::from),
        }
    };
    req.id.map(|id| response(id, result))
}

fn hello(
    shared: &Shared,
    session: &mut Option<u64>,
    socket: &TcpStream,
    params: Value,
) -> Result<Value, RpcError> {
    // A new hello ends the connection's session first, so a failed one leaves none.
    if let Some(old) = session.take() {
        shared.forget(old);
    }
    let h: Hello = serde_json::from_value(params)
        .map_err(|e| RpcError::new(code::INVALID_PARAMS, e.to_string()))?;
    if !same_token(&h.token, &shared.token) {
        return Err(RpcError::new(
            code::UNAUTHORIZED,
            "the token doesn't match; read it again from the connection file",
        ));
    }
    if h.protocol != crate::PROTOCOL {
        return Err(RpcError::new(
            code::PROTOCOL_MISMATCH,
            format!(
                "this Logos speaks protocol {}, the client {}",
                crate::PROTOCOL,
                h.protocol
            ),
        ));
    }
    if h.client.trim().is_empty() {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            "client must name the client",
        ));
    }
    let channel = match h.channel.as_str() {
        "api" => Channel::Api,
        "mcp" => Channel::Mcp,
        other => {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                format!("channel must be api or mcp, not {other}"),
            ));
        }
    };
    // A `logos serve` session is limited to its folder; otherwise to the project it names.
    let root = match (&shared.folder, &h.project) {
        (Some(f), _) => Some(f.clone()),
        (None, Some(p)) => Some(PathBuf::from(p)),
        (None, None) => None,
    };
    // The app may ask the user here; the client waits for the answer.
    let permissions = (shared.admit)(&h).map_err(|m| RpcError::new(code::REFUSED, m))?;
    let local = permissions.local.clone();
    let id = shared
        .layer
        .open_session(Actor::Client(h.client.clone()), channel, root.clone());
    shared.layer.set_permissions(id, permissions);
    *session = Some(id);
    if let Ok(s) = socket.try_clone() {
        let info = ClientInfo {
            session: id,
            client: h.client.clone(),
            channel: h.channel.clone(),
            project: root,
            since_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            local,
        };
        shared.clients.lock().unwrap().insert(id, (info, s));
        shared.changed();
    }
    Ok(serde_json::to_value(Welcome {
        session: id,
        protocol: crate::PROTOCOL,
        host: shared.host.clone(),
        logos_version: env!("CARGO_PKG_VERSION").into(),
    })
    .expect("welcome serializes"))
}
