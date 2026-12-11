//! The local API service: the capability layer over JSON-RPC 2.0 on a
//! WebSocket bound to `127.0.0.1`. The app runs one while it is open, and
//! `logos serve` runs one without it. `protocol/API.md` is the reference.
//!
//! A server writes a connection file with its port and a token made for this run of the
//! server; a client reads it, connects, and opens a session with `logos.hello`.

pub mod client;
pub mod connection;
pub mod local_clients;
pub mod protocol;
pub mod server;

pub use client::{Client, ClientError};
pub use connection::Connection;
pub use server::Server;

/// The protocol version a client and server must share, checked by `logos.hello`.
pub const PROTOCOL: u32 = 1;
