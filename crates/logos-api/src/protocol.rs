//! JSON-RPC 2.0 messages and the error codes of the local API.

use logos_capabilities::{CallError, ErrorKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Error codes. JSON-RPC's own are negative below -32600; Logos's are in the range JSON-RPC
/// leaves to servers (-32000 to -32099).
pub mod code {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    /// No `logos.hello` yet, or a wrong token.
    pub const UNAUTHORIZED: i64 = -32001;
    /// The client's protocol version isn't the server's.
    pub const PROTOCOL_MISMATCH: i64 = -32002;
    pub const NOT_FOUND: i64 = -32010;
    /// Refused by the approval policy, rejected by the user, or AI features are off.
    pub const REFUSED: i64 = -32011;
    /// NetLogo or the bridge reported an error.
    pub const ENGINE: i64 = -32012;
    pub const FAILED: i64 = -32013;
}

#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    /// Absent for a notification, which gets no response.
    #[serde(default)]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> RpcError {
        RpcError {
            code,
            message: message.into(),
            data: None,
        }
    }
}

impl From<CallError> for RpcError {
    fn from(e: CallError) -> RpcError {
        let code = match e.kind {
            ErrorKind::UnknownCapability => code::METHOD_NOT_FOUND,
            ErrorKind::InvalidParams => code::INVALID_PARAMS,
            ErrorKind::NotFound => code::NOT_FOUND,
            ErrorKind::Refused => code::REFUSED,
            ErrorKind::Engine => code::ENGINE,
            ErrorKind::Failed => code::FAILED,
        };
        RpcError {
            code,
            message: e.message,
            data: Some(serde_json::json!({ "kind": e.kind })),
        }
    }
}

/// A response to a request with an id.
pub fn response(id: Value, result: Result<Value, RpcError>) -> Value {
    match result {
        Ok(r) => serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err(e) => serde_json::json!({ "jsonrpc": "2.0", "id": id, "error": e }),
    }
}

/// `logos.hello`'s parameters: the first call on every connection.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hello {
    /// The token from the connection file.
    pub token: String,
    /// The client's name, shown in Activity and the undo history (`my-script`, `claude-code`).
    pub client: String,
    /// The protocol version the client speaks.
    pub protocol: u32,
    /// `api` for scripts and the Python client, `mcp` for the MCP server.
    #[serde(default = "api")]
    pub channel: String,
    /// The project folder the session works in; paths outside it are refused.
    #[serde(default)]
    pub project: Option<String>,
    /// The key of an agent the user marked as local (see `local_clients`), which
    /// `logos mcp` reads from `LOGOS_MCP_KEY`. A key Logos doesn't know fails the hello.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

fn api() -> String {
    "api".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Welcome {
    pub session: u64,
    pub protocol: u32,
    /// `app` or `serve`.
    pub host: String,
    pub logos_version: String,
}
