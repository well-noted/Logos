//! What the server sends: responses, notifications and binary frames, written by one thread in
//! the order they are handed over, so a command's printed output arrives before its response
//! (the app relies on this order, `crates/logos-app/src/session.rs`).

use std::io::{BufWriter, Write};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use logos_bridge_client::protocol::{Kind, write_frame};
use serde_json::{Value as Json, json};

/// The protocol's error codes (PROTOCOL.md section 8).
pub mod code {
    pub const NOT_INITIALIZED: i64 = 1000;
    pub const COMPILER_ERROR: i64 = 1001;
    pub const RUNTIME_ERROR: i64 = 1002;
    pub const NO_SUCH_WORKSPACE: i64 = 1003;
    pub const MODEL_OPEN_FAILED: i64 = 1004;
    pub const BUSY: i64 = 1005;
    pub const PROTOCOL_MISMATCH: i64 = 1006;
    pub const INTERNAL: i64 = 1099;
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
}

enum Message {
    Json(Vec<u8>),
    Binary(Vec<u8>),
}

/// A handle for sending; clones share the writer.
#[derive(Clone)]
pub struct Outbox {
    tx: Sender<Message>,
}

impl Outbox {
    /// Starts the writer thread on `output`. It ends when every `Outbox` is dropped or the
    /// stream fails.
    pub fn start(output: Box<dyn Write + Send>) -> (Outbox, JoinHandle<()>) {
        let (tx, rx) = mpsc::channel::<Message>();
        let writer = std::thread::Builder::new()
            .name("logos-native-writer".into())
            .spawn(move || {
                let mut out = BufWriter::with_capacity(1 << 16, output);
                while let Ok(first) = rx.recv() {
                    // Write whatever is waiting, then flush once.
                    let mut next = Some(first);
                    while let Some(m) = next {
                        let written = match m {
                            Message::Json(b) => write_frame(&mut out, Kind::Json, &b),
                            Message::Binary(b) => write_frame(&mut out, Kind::Binary, &b),
                        };
                        if written.is_err() {
                            return;
                        }
                        next = rx.try_recv().ok();
                    }
                    if out.flush().is_err() {
                        return;
                    }
                }
            })
            .expect("start the writer thread");
        (Outbox { tx }, writer)
    }

    fn json(&self, value: Json) {
        let bytes = serde_json::to_vec(&value).expect("JSON values serialize");
        let _ = self.tx.send(Message::Json(bytes));
    }

    pub fn result(&self, id: u64, result: Json) {
        self.json(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    /// An error response; `id` is None for a request that couldn't be read.
    pub fn error(&self, id: Option<u64>, code: i64, message: &str, data: Option<Json>) {
        let mut error = json!({ "code": code, "message": message });
        if let Some(data) = data {
            error["data"] = data;
        }
        self.json(json!({ "jsonrpc": "2.0", "id": id, "error": error }));
    }

    pub fn notify(&self, method: &str, params: Json) {
        self.json(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// A binary data frame (PROTOCOL.md section 6), already encoded.
    pub fn frame(&self, bytes: Vec<u8>) {
        let _ = self.tx.send(Message::Binary(bytes));
    }
}
