//! `logos mcp`: the Model Context Protocol over standard input and output, so coding
//! assistants and other agents can use Logos. Every capability is a tool. The calls go to the
//! running app through the local API, as a client on the `mcp` channel, so the user approves
//! them there; without the app, to a headless layer on the folder's files, which may do only
//! what `--allow` grants.
//!
//! The server speaks MCP 2026-07-28, where every request carries its protocol version in
//! `_meta`, and the earlier revisions that start with `initialize` (2025-11-25 back to
//! 2024-11-05) for clients that still use them ("dual-era", MCP versioning page).
//! Standard output carries only MCP messages; Activity and errors go to standard error.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use logos_api::{Client, ClientError};
use logos_capabilities::{
    Actor, CallError, Category, Channel, DiskHost, ErrorKind, Info, Layer, NoEnvironment,
    Permissions,
};
use serde_json::{Map, Value, json};

pub const USAGE: &str =
    "  logos mcp [FOLDER] [--app | --headless] [--allow CATEGORIES] [--no-netlogo] [--name NAME]

  mcp            serve the Model Context Protocol on standard input and output for the model
                 in FOLDER (default: the current folder), for coding assistants and agents.
                 Calls go to the running Logos app, which asks the user to approve changes;
                 without the app, to the files in FOLDER
    --app          use the app only; fail if it isn't running
    --headless     don't use the app, even if it is running
    --allow C      headless only: what calls may do besides reading, as a comma list of
                   edit, run, experiment, spend, network (default: nothing; reads only,
                   and runs none of the model's code)
    --no-netlogo   headless only: don't start NetLogo; code is parsed with Logos's own
                   primitive table, so names in procedures aren't resolved in code that uses
                   extensions
    --name NAME    the name Activity shows for the client (default: the name the MCP client
                   gives, such as claude-code)

  LOGOS_MCP_KEY    a local agent's key from Logos's Settings (Local agents): the agent's model
                   runs on this computer, so projects whose data may go only to local
                   providers give it their data under their grants";

/// The revision with per-request metadata, and the ones that start with `initialize`, newest
/// first.
pub const MODERN: &str = "2026-07-28";
pub const LEGACY: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const UNSUPPORTED_PROTOCOL_VERSION: i64 = -32022;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INVALID_REQUEST: i64 = -32600;
const PARSE_ERROR: i64 = -32700;

const INSTRUCTIONS: &str = "Logos is an IDE for NetLogo models. Call project_open with the \
model file first; the other tools work on that model. Tools that change something (their \
descriptions name the categories) may wait until the user approves them in Logos, or be \
refused. Edits are undo steps in the app, and the model file changes only when the user saves \
or a tool applies the edit.";

/// The MCP tool name for a capability: dots become underscores, because clients such as
/// Claude Code pass tool names on to model APIs that allow only letters, digits, `_` and `-`.
pub fn tool_name(capability: &str) -> String {
    capability.replace('.', "_")
}

/// The capability table, as the layer lists it.
pub fn table() -> Vec<Info> {
    Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment)))).table()
}

/// One tool per capability, in table order.
pub fn tools(table: &[Info]) -> Vec<Value> {
    table.iter().map(tool).collect()
}

fn tool(info: &Info) -> Value {
    let reads_only = info.categories.iter().all(|c| *c == Category::Read);
    let what = if reads_only {
        "Reads only.".to_owned()
    } else {
        let names: Vec<&str> = info
            .categories
            .iter()
            .filter(|c| **c != Category::Read)
            .map(|c| c.as_str())
            .collect();
        format!(
            "Categories: {}. May wait for the user's approval in Logos.",
            names.join(", ")
        )
    };
    let mut schema = info.params.clone();
    // Tool arguments are always an object.
    if let Some(o) = schema.as_object_mut() {
        o.insert("type".into(), "object".into());
        o.remove("title");
    }
    let open_world = info
        .categories
        .iter()
        .any(|c| matches!(c, Category::Spend | Category::Network));
    json!({
        "name": tool_name(&info.name),
        "title": info.name,
        "description": format!("{} {what} (Logos capability {}.)", info.description, info.name),
        "inputSchema": schema,
        "annotations": {
            "readOnlyHint": reads_only,
            "destructiveHint": !reads_only && info.categories.contains(&Category::Edit),
            "openWorldHint": open_world,
        },
    })
}

/// Where calls go.
pub trait Backend {
    /// Calls a capability as `client`.
    fn call(&mut self, client: &str, capability: &str, params: Value) -> Result<Value, CallError>;
}

/// Which backend to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Auto,
    App,
    Headless,
}

/// The app or a headless layer, chosen on the first call so that a client which only lists
/// tools never shows the user an approval card.
pub struct Connect {
    folder: PathBuf,
    connection_dir: Option<PathBuf>,
    mode: Use,
    allowed: Vec<Category>,
    netlogo: bool,
    /// A local agent's key, from `LOGOS_MCP_KEY`.
    key: Option<String>,
    to: Option<To>,
}

enum To {
    App(Box<Client>),
    Headless(Arc<Layer>, u64),
}

impl Connect {
    pub fn new(folder: PathBuf, mode: Use, allowed: Vec<Category>, netlogo: bool) -> Connect {
        Connect {
            folder,
            connection_dir: logos_api::connection::folder(),
            mode,
            allowed,
            netlogo,
            key: None,
            to: None,
        }
    }

    /// Connects with a local agent's key: the app or server checks it, or, headless, this
    /// process does, against the agents marked in Logos's configuration folder.
    pub fn with_key(mut self, key: Option<String>) -> Connect {
        self.key = key.filter(|k| !k.trim().is_empty());
        self
    }

    /// The app, or a `logos serve` on the same folder. A server that answers and refuses the
    /// client is final: the user said no, and going around the app would undo that.
    fn app(&self, client: &str) -> Result<Option<Client>, CallError> {
        let Some(dir) = &self.connection_dir else {
            return Ok(None);
        };
        let project = self.folder.to_string_lossy().into_owned();
        let same = |f: &Path| {
            logos_lsp::program::normalize(f) == logos_lsp::program::normalize(&self.folder)
        };
        for c in logos_api::connection::list(dir) {
            if c.host != "app" && !c.folder.as_deref().is_some_and(same) {
                continue;
            }
            match Client::connect_with_key(&c, client, "mcp", Some(&project), self.key.as_deref()) {
                Ok(cl) => return Ok(Some(cl)),
                Err(ClientError::Rpc(e)) => {
                    return Err(CallError::new(
                        ErrorKind::Refused,
                        format!(
                            "{} (logos mcp --headless works on the files without the app)",
                            e.message
                        ),
                    ));
                }
                Err(_) => continue,
            }
        }
        Ok(None)
    }

    fn connect(&mut self, client: &str) -> Result<&mut To, CallError> {
        if self.to.is_none() {
            let app = match self.mode {
                Use::Headless => None,
                _ => self.app(client)?,
            };
            self.to = Some(match app {
                Some(c) => {
                    eprintln!(
                        "logos mcp: connected to the Logos {} as {client}",
                        c.welcome.host
                    );
                    To::App(Box::new(c))
                }
                None if self.mode == Use::App => {
                    return Err(CallError::failed(
                        "the Logos app isn't running; start it and open the project, or run \
                         logos mcp without --app",
                    ));
                }
                None => {
                    let local = logos_api::local_clients::check(
                        logos_api::local_clients::folder().as_deref(),
                        self.key.as_deref(),
                    )
                    .map_err(|m| CallError::new(ErrorKind::Refused, m))?;
                    eprintln!(
                        "logos mcp: the Logos app isn't running; working on the files in {}",
                        self.folder.display()
                    );
                    if let Some(l) = &local {
                        eprintln!("logos mcp: marked as the local agent {}", l.name);
                    }
                    let layer = Arc::new(crate::serve::headless_layer(
                        &self.folder,
                        self.netlogo,
                        "logos mcp",
                    ));
                    let id = layer.open_session(
                        Actor::Client(client.to_owned()),
                        Channel::Mcp,
                        Some(self.folder.clone()),
                    );
                    layer.set_permissions(
                        id,
                        Permissions {
                            granted: Some(self.allowed.clone()),
                            local: local.map(|l| l.id),
                            ..Permissions::default()
                        },
                    );
                    To::Headless(layer, id)
                }
            });
        }
        Ok(self.to.as_mut().expect("connected"))
    }
}

impl Backend for Connect {
    fn call(&mut self, client: &str, capability: &str, params: Value) -> Result<Value, CallError> {
        let result = match self.connect(client)? {
            To::Headless(layer, id) => return layer.call(*id, capability, params),
            To::App(c) => c.call(capability, params),
        };
        result.map_err(|e| match e {
            ClientError::Rpc(e) => CallError::new(kind_of(e.code), e.message),
            other => {
                // The app closed or went away: connect again on the next call.
                self.to = None;
                CallError::failed(format!("lost the connection to Logos: {other}"))
            }
        })
    }
}

fn kind_of(code: i64) -> ErrorKind {
    use logos_api::protocol::code;
    match code {
        code::METHOD_NOT_FOUND => ErrorKind::UnknownCapability,
        code::INVALID_PARAMS => ErrorKind::InvalidParams,
        code::NOT_FOUND => ErrorKind::NotFound,
        code::REFUSED | code::UNAUTHORIZED => ErrorKind::Refused,
        code::ENGINE => ErrorKind::Engine,
        _ => ErrorKind::Failed,
    }
}

/// The protocol state of one standard-input stream.
pub struct Mcp<B: Backend> {
    backend: B,
    table: Vec<Info>,
    tools: Vec<Value>,
    /// The revision an `initialize` chose, for a client of an earlier revision.
    legacy: Option<String>,
    /// The client's name: `--name`, else what the client reports.
    name: Option<String>,
    named: bool,
}

struct Reply {
    result: Result<Value, (i64, String, Option<Value>)>,
}

impl<B: Backend> Mcp<B> {
    pub fn new(backend: B, name: Option<String>) -> Mcp<B> {
        let table = table();
        let tools = tools(&table);
        Mcp {
            backend,
            table,
            tools,
            legacy: None,
            named: name.is_some(),
            name,
        }
    }

    /// The response to one line, or `None` for a notification or an empty line.
    pub fn handle(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => return Some(error(Value::Null, PARSE_ERROR, &e.to_string(), None)),
        };
        let Some(obj) = msg.as_object() else {
            return Some(error(
                Value::Null,
                INVALID_REQUEST,
                "send one JSON-RPC message per line; batches are not supported",
                None,
            ));
        };
        let id = obj.get("id").cloned();
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            // A response from the client: the server sends no requests, so none is expected.
            return None;
        };
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        let id = id?; // Notifications (initialized, cancelled) need nothing.
        let reply = self.request(method, &params);
        Some(match reply.result {
            Ok(mut r) => {
                if self.legacy.is_none()
                    && let Some(o) = r.as_object_mut()
                {
                    o.insert("resultType".into(), "complete".into());
                }
                json!({ "jsonrpc": "2.0", "id": id, "result": r }).to_string()
            }
            Err((code, message, data)) => error(id, code, &message, data),
        })
    }

    fn request(&mut self, method: &str, params: &Value) -> Reply {
        let meta = params.get("_meta");
        if method == "initialize" {
            return self.initialize(params);
        }
        if let Some(v) = meta
            .and_then(|m| m.get("io.modelcontextprotocol/protocolVersion"))
            .and_then(Value::as_str)
        {
            if v != MODERN {
                return unsupported(v);
            }
            // A modern request is served statelessly, even after an `initialize`.
            self.legacy = None;
            if !self.named
                && let Some(n) = meta
                    .and_then(|m| m.get("io.modelcontextprotocol/clientInfo"))
                    .and_then(|c| c.get("name"))
                    .and_then(Value::as_str)
            {
                self.name = Some(n.to_owned());
            }
        } else if self.legacy.is_none() && method != "ping" {
            return Reply {
                result: Err((
                    INVALID_PARAMS,
                    format!(
                        "send _meta[\"io.modelcontextprotocol/protocolVersion\"] = \"{MODERN}\", \
                         or start with initialize"
                    ),
                    None,
                )),
            };
        }
        let result = match method {
            "server/discover" => Ok(json!({
                "supportedVersions": supported(),
                "capabilities": { "tools": {} },
                "instructions": INSTRUCTIONS,
                "_meta": { "io.modelcontextprotocol/serverInfo": server_info() },
                "ttlMs": 3_600_000,
                "cacheScope": "public",
            })),
            "ping" => Ok(json!({})),
            "tools/list" => {
                let mut r = json!({ "tools": self.tools });
                if self.legacy.is_none() {
                    // The table is fixed for the life of the process.
                    r["ttlMs"] = json!(3_600_000);
                    r["cacheScope"] = json!("public");
                }
                Ok(r)
            }
            "tools/call" => self.call(params),
            other => Err((
                METHOD_NOT_FOUND,
                format!("logos mcp has no method {other}"),
                None,
            )),
        };
        Reply { result }
    }

    fn initialize(&mut self, params: &Value) -> Reply {
        let asked = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or("");
        let chosen = if LEGACY.contains(&asked) {
            asked
        } else {
            LEGACY[0]
        };
        self.legacy = Some(chosen.to_owned());
        if !self.named
            && let Some(n) = params
                .get("clientInfo")
                .and_then(|c| c.get("name"))
                .and_then(Value::as_str)
        {
            self.name = Some(n.to_owned());
        }
        Reply {
            result: Ok(json!({
                "protocolVersion": chosen,
                "capabilities": { "tools": {} },
                "serverInfo": server_info(),
                "instructions": INSTRUCTIONS,
            })),
        }
    }

    fn call(&mut self, params: &Value) -> Result<Value, (i64, String, Option<Value>)> {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("");
        let Some(info) = self.table.iter().find(|i| tool_name(&i.name) == name) else {
            return Err((INVALID_PARAMS, format!("unknown tool: {name}"), None));
        };
        let capability = info.name.clone();
        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => Value::Object(Map::new()),
            Some(a) => a.clone(),
        };
        let client = self.name.clone().unwrap_or_else(|| "mcp-agent".into());
        // Errors from the capability go back in the result, so the model can read them and
        // try again (MCP tools page).
        Ok(match self.backend.call(&client, &capability, arguments) {
            Ok(v) => {
                // An image a capability returns (data.read.c) also goes as MCP image
                // content, and not a second time as base64 in the text.
                let image = v
                    .pointer("/image/data")
                    .and_then(Value::as_str)
                    .zip(v.pointer("/image/mimeType").and_then(Value::as_str))
                    .map(|(data, mime)| json!({ "type": "image", "data": data, "mimeType": mime }));
                let mut shown = v.clone();
                if image.is_some() {
                    shown["image"]["data"] = json!("(in the image content)");
                }
                let mut content = vec![json!({ "type": "text", "text": text_of(&shown) })];
                content.extend(image);
                let mut r = json!({
                    "content": content,
                    "isError": false,
                });
                // Before 2026-07-28, structured content had to be an object.
                if self.legacy.is_none() || v.is_object() {
                    r["structuredContent"] = v;
                }
                r
            }
            Err(e) => json!({
                "content": [{ "type": "text", "text": format!("{} ({})", e.message, kind_name(&e.kind)) }],
                "isError": true,
            }),
        })
    }
}

fn kind_name(k: &ErrorKind) -> String {
    serde_json::to_value(k)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("{k:?}"))
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

fn supported() -> Vec<&'static str> {
    std::iter::once(MODERN)
        .chain(LEGACY.iter().copied())
        .collect()
}

fn server_info() -> Value {
    json!({ "name": "logos", "title": "Logos", "version": env!("CARGO_PKG_VERSION") })
}

fn unsupported(requested: &str) -> Reply {
    Reply {
        result: Err((
            UNSUPPORTED_PROTOCOL_VERSION,
            "Unsupported protocol version".into(),
            Some(json!({ "supported": supported(), "requested": requested })),
        )),
    }
}

fn error(id: Value, code: i64, message: &str, data: Option<Value>) -> String {
    let mut e = json!({ "code": code, "message": message });
    if let Some(d) = data {
        e["data"] = d;
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": e }).to_string()
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let mut folder = PathBuf::from(".");
    let mut mode = Use::Auto;
    let mut allowed = Vec::new();
    let mut netlogo = true;
    let mut name = None;
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--app" => mode = Use::App,
            "--headless" => mode = Use::Headless,
            "--allow" => {
                i += 1;
                allowed =
                    crate::serve::parse_categories(args.get(i).ok_or("--allow needs a list")?)?;
            }
            "--no-netlogo" => netlogo = false,
            "--name" => {
                i += 1;
                name = Some((*args.get(i).ok_or("--name needs a name")?).to_owned());
            }
            a if a.starts_with("--") => return Err(format!("unknown option {a}\n\n{USAGE}")),
            a => folder = PathBuf::from(a),
        }
        i += 1;
    }
    let folder = std::path::absolute(&folder).map_err(|e| e.to_string())?;
    if !folder.is_dir() {
        return Err(format!("{} is not a folder", folder.display()));
    }
    let key = std::env::var(logos_api::local_clients::KEY_ENV).ok();
    let mut mcp = Mcp::new(
        Connect::new(folder, mode, allowed, netlogo).with_key(key),
        name,
    );
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        // End of input is the client's way of stopping the server.
        let Ok(line) = line else { break };
        if let Some(reply) = mcp.handle(&line) {
            writeln!(out, "{reply}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo(Vec<(String, String)>);

    impl Backend for Echo {
        fn call(
            &mut self,
            client: &str,
            capability: &str,
            params: Value,
        ) -> Result<Value, CallError> {
            self.0.push((client.to_owned(), capability.to_owned()));
            if capability == "data.read" {
                return Ok(json!({
                    "path": "data/fig.png",
                    "image": { "mimeType": "image/png", "data": "iVBORw0K", "width": 1, "height": 1 },
                }));
            }
            if capability == "model.set_code" {
                return Err(CallError::new(
                    ErrorKind::Refused,
                    "the user rejected model.set_code",
                ));
            }
            Ok(json!({ "echo": params }))
        }
    }

    fn modern(method: &str, params: Value) -> String {
        let mut p = params;
        p["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": MODERN,
            "io.modelcontextprotocol/clientCapabilities": {},
            "io.modelcontextprotocol/clientInfo": { "name": "claude-code", "version": "2" },
        });
        json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": p }).to_string()
    }

    fn reply(m: &mut Mcp<Echo>, line: &str) -> Value {
        serde_json::from_str(&m.handle(line).expect("a reply")).unwrap()
    }

    /// The tool list is the capability table, one tool per capability, in table order.
    #[test]
    fn tools_are_the_capability_table() {
        let mut m = Mcp::new(Echo(Vec::new()), None);
        let r = reply(&mut m, &modern("tools/list", json!({})));
        let tools = r["result"]["tools"].as_array().unwrap();
        let table = table();
        assert_eq!(tools.len(), table.len());
        let mut names = std::collections::HashSet::new();
        for (t, info) in tools.iter().zip(&table) {
            let name = t["name"].as_str().unwrap();
            assert_eq!(name, tool_name(&info.name));
            assert!(
                name.len() <= 64
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            );
            assert!(names.insert(name.to_owned()), "{name} twice");
            assert_eq!(t["title"], info.name);
            assert_eq!(t["inputSchema"]["type"], "object");
            assert!(
                t["description"]
                    .as_str()
                    .unwrap()
                    .starts_with(&info.description)
            );
            let reads = info.categories.iter().all(|c| *c == Category::Read);
            assert_eq!(t["annotations"]["readOnlyHint"], reads);
        }
        assert_eq!(r["result"]["resultType"], "complete");
        assert_eq!(r["result"]["cacheScope"], "public");
    }

    #[test]
    fn modern_requests_carry_their_version() {
        let mut m = Mcp::new(Echo(Vec::new()), None);
        let r = reply(&mut m, &modern("server/discover", json!({})));
        assert_eq!(r["result"]["supportedVersions"][0], MODERN);
        assert_eq!(
            r["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
            "logos"
        );
        let old = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list",
            "params": { "_meta": { "io.modelcontextprotocol/protocolVersion": "1900-01-01" } } });
        let r = reply(&mut m, &old.to_string());
        assert_eq!(r["error"]["code"], UNSUPPORTED_PROTOCOL_VERSION);
        assert_eq!(r["error"]["data"]["requested"], "1900-01-01");
        // Without a version and without initialize, the request is refused.
        let bare = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" });
        assert_eq!(
            reply(&mut m, &bare.to_string())["error"]["code"],
            INVALID_PARAMS
        );
    }

    /// An image result is MCP image content, with the structured result kept whole.
    #[test]
    fn image_results_are_image_content() {
        let mut m = Mcp::new(Echo(Vec::new()), None);
        let r = reply(
            &mut m,
            &modern(
                "tools/call",
                json!({ "name": "data_read", "arguments": { "path": "data/fig.png" } }),
            ),
        );
        let content = r["result"]["content"].as_array().unwrap();
        assert_eq!(
            content[1],
            json!({ "type": "image", "data": "iVBORw0K", "mimeType": "image/png" })
        );
        let text = content[0]["text"].as_str().unwrap();
        assert!(
            !text.contains("iVBORw0K") && text.contains("data/fig.png"),
            "{text}"
        );
        assert_eq!(
            r["result"]["structuredContent"]["image"]["data"],
            "iVBORw0K"
        );
    }

    #[test]
    fn calls_reach_the_backend_with_the_client_name() {
        let mut m = Mcp::new(Echo(Vec::new()), None);
        let r = reply(
            &mut m,
            &modern(
                "tools/call",
                json!({ "name": "model_outline", "arguments": { "a": 1 } }),
            ),
        );
        assert_eq!(r["result"]["isError"], false);
        assert_eq!(r["result"]["structuredContent"]["echo"]["a"], 1);
        let r = reply(
            &mut m,
            &modern(
                "tools/call",
                json!({ "name": "model_set_code", "arguments": {} }),
            ),
        );
        assert_eq!(r["result"]["isError"], true);
        assert!(
            r["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("rejected")
        );
        let r = reply(&mut m, &modern("tools/call", json!({ "name": "nothing" })));
        assert_eq!(r["error"]["code"], INVALID_PARAMS);
        assert_eq!(
            m.backend.0,
            vec![
                ("claude-code".to_owned(), "model.outline".to_owned()),
                ("claude-code".to_owned(), "model.set_code".to_owned()),
            ]
        );
    }

    #[test]
    fn legacy_clients_start_with_initialize() {
        let mut m = Mcp::new(Echo(Vec::new()), Some("agent".into()));
        let init = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": { "name": "claude-code", "version": "2" } } });
        let r = reply(&mut m, &init.to_string());
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert!(r["result"].get("resultType").is_none());
        assert!(
            m.handle(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .is_none()
        );
        let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let r = reply(&mut m, &list.to_string());
        assert!(r["result"]["tools"].as_array().unwrap().len() > 10);
        assert!(r["result"].get("ttlMs").is_none());
        let call = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "model_code" } });
        reply(&mut m, &call.to_string());
        // --name wins over the name the client gives.
        assert_eq!(m.backend.0[0].0, "agent");
        // A version the server doesn't know gets the newest earlier revision.
        let init = json!({ "jsonrpc": "2.0", "id": 3, "method": "initialize",
            "params": { "protocolVersion": "2024-01-01" } });
        assert_eq!(
            reply(&mut m, &init.to_string())["result"]["protocolVersion"],
            LEGACY[0]
        );
    }
}
