//! Connection files: how a client finds a running server and proves it may use it.
//!
//! Each server writes `api/<host>-<pid>.json` in Logos's configuration folder, readable only
//! by the user on Unix (Windows keeps the folder private to the user's profile). The file is
//! removed when the server stops. The token is made new for each run of a server, so a token
//! from an earlier run is refused.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// What a connection file holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub protocol: u32,
    /// `app` (the desktop app) or `serve` (`logos serve`).
    pub host: String,
    pub port: u16,
    pub token: String,
    pub pid: u32,
    /// For `logos serve`, the folder it serves.
    #[serde(default)]
    pub folder: Option<PathBuf>,
}

impl Connection {
    pub fn url(&self) -> String {
        format!("ws://127.0.0.1:{}", self.port)
    }
}

/// The folder connection files go in: `api` in Logos's configuration folder.
pub fn folder() -> Option<PathBuf> {
    logos_secrets::config_dir().map(|d| d.join("api"))
}

/// Writes a connection file that only the user can read, and returns its path.
pub fn write(dir: &Path, c: &Connection) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}-{}.json", c.host, c.pid));
    let text = serde_json::to_string_pretty(c).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    write_private(&tmp, text.as_bytes())?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

#[cfg(unix)]
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)
}

#[cfg(not(unix))]
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

/// The connection files in `dir`, the app's first (agents act on the models the user
/// has open), then `logos serve`'s, newest first within each. Files that can't be read are
/// skipped; a file left by a server that crashed fails to connect, and the client tries the
/// next.
pub fn list(dir: &Path) -> Vec<Connection> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(bool, std::time::SystemTime, Connection)> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let modified = e.metadata().and_then(|m| m.modified()).ok()?;
            let c: Connection =
                serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok()?;
            Some((c.host != "app", modified, c))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    found.into_iter().map(|(_, _, c)| c).collect()
}

/// Removes connection files whose server no longer listens: left behind by a server that was
/// killed before it could remove its own.
pub fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.filter_map(Result::ok) {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let Some(c) = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Connection>(&t).ok())
        else {
            continue;
        };
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], c.port));
        if std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(300))
            .is_err()
        {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// A new random token: 32 bytes as hex.
pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system's random number generator");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Compares tokens in time that doesn't depend on where they differ.
pub fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}
