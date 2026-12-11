//! A synchronous client, for tests, the MCP server and Rust programs. The Python client
//! speaks the same protocol.

use std::net::TcpStream;

use serde_json::{Value, json};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

use crate::connection::Connection;
use crate::protocol::{Hello, RpcError, Welcome};

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("cannot connect: {0}")]
    Connect(String),
    #[error("the connection closed: {0}")]
    Closed(String),
    #[error("{} ({})", .0.message, .0.code)]
    Rpc(RpcError),
    #[error("not a JSON-RPC response: {0}")]
    Protocol(String),
}

pub struct Client {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    pub welcome: Welcome,
}

impl Client {
    /// Connects and opens a session. `channel` is `api` or `mcp`.
    pub fn connect(
        c: &Connection,
        client: &str,
        channel: &str,
        project: Option<&str>,
    ) -> Result<Client, ClientError> {
        Client::connect_with_key(c, client, channel, project, None)
    }

    /// As `connect`, with a local agent's key.
    pub fn connect_with_key(
        c: &Connection,
        client: &str,
        channel: &str,
        project: Option<&str>,
        key: Option<&str>,
    ) -> Result<Client, ClientError> {
        let (ws, _) =
            tungstenite::connect(c.url()).map_err(|e| ClientError::Connect(e.to_string()))?;
        let mut me = Client {
            ws,
            next_id: 1,
            welcome: Welcome {
                session: 0,
                protocol: 0,
                host: String::new(),
                logos_version: String::new(),
            },
        };
        let hello = Hello {
            token: c.token.clone(),
            client: client.into(),
            protocol: crate::PROTOCOL,
            channel: channel.into(),
            project: project.map(String::from),
            key: key.map(String::from),
        };
        let w = me.call("logos.hello", serde_json::to_value(hello).unwrap())?;
        me.welcome = serde_json::from_value(w).map_err(|e| ClientError::Protocol(e.to_string()))?;
        Ok(me)
    }

    /// Connects to the first server in the connection folder that answers: the app's if it
    /// is running, otherwise a `logos serve`.
    pub fn connect_any(
        dir: &std::path::Path,
        client: &str,
        channel: &str,
        project: Option<&str>,
    ) -> Result<Client, ClientError> {
        let mut last = ClientError::Connect(format!("no Logos server found in {}", dir.display()));
        for c in crate::connection::list(dir) {
            match Client::connect(&c, client, channel, project) {
                Ok(cl) => return Ok(cl),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Calls a method and waits for its response.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, ClientError> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.ws
            .send(Message::text(req.to_string()))
            .map_err(|e| ClientError::Closed(e.to_string()))?;
        loop {
            let msg = self
                .ws
                .read()
                .map_err(|e| ClientError::Closed(e.to_string()))?;
            let Message::Text(t) = msg else { continue };
            let v: Value =
                serde_json::from_str(&t).map_err(|e| ClientError::Protocol(e.to_string()))?;
            // Notifications have no id; responses to this call carry it.
            if v.get("id") != Some(&json!(id)) {
                continue;
            }
            if let Some(e) = v.get("error") {
                let e: RpcError = serde_json::from_value(e.clone())
                    .map_err(|e| ClientError::Protocol(e.to_string()))?;
                return Err(ClientError::Rpc(e));
            }
            return v
                .get("result")
                .cloned()
                .ok_or_else(|| ClientError::Protocol(v.to_string()));
        }
    }

    /// Sends a notification: a call without an id, which gets no response.
    pub fn notify(&mut self, method: &str, params: Value) -> Result<(), ClientError> {
        let req = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        self.ws
            .send(Message::text(req.to_string()))
            .map_err(|e| ClientError::Closed(e.to_string()))
    }

    /// Sends raw text, for testing what the server does with malformed messages.
    pub fn send_raw(&mut self, text: &str) -> Result<Value, ClientError> {
        self.ws
            .send(Message::text(text.to_owned()))
            .map_err(|e| ClientError::Closed(e.to_string()))?;
        loop {
            if let Message::Text(t) = self
                .ws
                .read()
                .map_err(|e| ClientError::Closed(e.to_string()))?
            {
                return serde_json::from_str(&t).map_err(|e| ClientError::Protocol(e.to_string()));
            }
        }
    }

    pub fn close(mut self) {
        let _ = self.ws.close(None);
        let _ = self.ws.flush();
    }
}
