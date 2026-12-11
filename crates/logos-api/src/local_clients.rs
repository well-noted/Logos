//! Local agents: MCP clients the user has marked as running their
//! model on this computer. A project whose data may go only to local providers
//! (`[data.access] local-only`) gives its data to these, under its grants, and to no other
//! MCP client.
//!
//! The name an MCP client reports is its own claim, and the connection file's token is shared
//! by every client, so neither can carry this trust. Instead Logos makes a key for each agent
//! the user marks, shows it once, and keeps only its SHA-256 hash, in `local-clients.json` in
//! Logos's configuration folder (private to the user, like the connection files). The agent's
//! MCP configuration gives the key to `logos mcp` in `LOGOS_MCP_KEY`, which sends it in
//! `logos.hello` (or checks it itself when headless). Logos can't check where the agent's
//! model runs; marking it is the user's statement that it runs here.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::connection::{new_token, same_token, write_private};

/// The environment variable `logos mcp` reads the key from.
pub const KEY_ENV: &str = "LOGOS_MCP_KEY";

/// The file the marked agents are kept in, in Logos's configuration folder.
pub const FILE: &str = "local-clients.json";

/// Keys start with this, so a key pasted in the wrong place is recognizable.
const PREFIX: &str = "logos-local-";

/// An agent the user marked as local: the hash of its key, never the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalClient {
    pub id: String,
    /// The name the user gave it, shown in Settings.
    pub name: String,
    pub key_hash: String,
    /// Milliseconds since 1970-01-01 UTC.
    pub made_ms: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Stored {
    clients: Vec<LocalClient>,
}

/// Logos's configuration folder, where the file is kept.
pub fn folder() -> Option<PathBuf> {
    logos_secrets::config_dir()
}

fn hash(key: &str) -> String {
    Sha256::digest(key.trim().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The marked agents in `dir`; none when the file is missing or can't be read.
pub fn list(dir: &Path) -> Vec<LocalClient> {
    std::fs::read_to_string(dir.join(FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<Stored>(&t).ok())
        .map(|s| s.clients)
        .unwrap_or_default()
}

fn save(dir: &Path, clients: Vec<LocalClient>) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(FILE);
    let text = serde_json::to_string_pretty(&Stored { clients }).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    write_private(&tmp, text.as_bytes())?;
    std::fs::rename(&tmp, &path)
}

/// Marks a new agent as local: returns it and its key, which is not kept and can't be shown
/// again.
pub fn add(dir: &Path, name: &str) -> std::io::Result<(LocalClient, String)> {
    let name = name.trim();
    if name.is_empty() {
        return Err(std::io::Error::other("name the agent"));
    }
    let key = format!("{PREFIX}{}", new_token());
    let client = LocalClient {
        id: new_token()[..16].to_owned(),
        name: name.to_owned(),
        key_hash: hash(&key),
        made_ms: now_ms(),
    };
    let mut all = list(dir);
    all.push(client.clone());
    save(dir, all)?;
    Ok((client, key))
}

/// Removes a mark: its key stops working. Whether there was one with that id.
pub fn remove(dir: &Path, id: &str) -> std::io::Result<bool> {
    let mut all = list(dir);
    let before = all.len();
    all.retain(|c| c.id != id);
    if all.len() == before {
        return Ok(false);
    }
    save(dir, all)?;
    Ok(true)
}

/// The agent a key belongs to, if any.
pub fn find(dir: &Path, key: &str) -> Option<LocalClient> {
    let h = hash(key);
    list(dir).into_iter().find(|c| same_token(&c.key_hash, &h))
}

/// What a connection's key means: no key, a marked agent, or a refusal for a key Logos
/// doesn't know (a typo, or a mark the user removed), which fails the connection rather than
/// leaving the agent to find out later that its data is refused.
pub fn check(dir: Option<&Path>, key: Option<&str>) -> Result<Option<LocalClient>, String> {
    let Some(key) = key.map(str::trim).filter(|k| !k.is_empty()) else {
        return Ok(None);
    };
    dir.and_then(|d| find(d, key)).map(Some).ok_or_else(|| {
        format!(
            "the key in {KEY_ENV} isn't one of the local agents in Logos's Settings (it may \
             have been removed); make a new one there, or remove {KEY_ENV} from the agent's \
             MCP configuration"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_kept_only_as_hashes_and_stop_working_when_removed() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(check(Some(d), None), Ok(None));
        assert_eq!(check(Some(d), Some("  ")), Ok(None));
        let (a, key_a) = add(d, " Ollama agent ").unwrap();
        let (b, key_b) = add(d, "LM Studio agent").unwrap();
        assert_eq!(a.name, "Ollama agent");
        assert!(key_a.starts_with(PREFIX) && key_a != key_b && a.id != b.id);
        let text = std::fs::read_to_string(d.join(FILE)).unwrap();
        assert!(!text.contains(&key_a[PREFIX.len()..]), "{text}");
        assert!(text.contains(&a.key_hash));
        assert_eq!(find(d, &key_a), Some(a.clone()));
        assert_eq!(
            check(Some(d), Some(&format!("{key_b}\n"))),
            Ok(Some(b.clone()))
        );
        // A key Logos didn't make, and any key with no folder, are refused.
        assert!(check(Some(d), Some("logos-local-0000")).is_err());
        assert!(check(None, Some(&key_a)).is_err());
        assert!(add(d, " ").is_err());
        assert!(remove(d, &a.id).unwrap());
        assert!(!remove(d, &a.id).unwrap());
        assert_eq!(find(d, &key_a), None);
        assert!(check(Some(d), Some(&key_a)).is_err());
        assert_eq!(list(d), vec![b]);
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        add(dir.path(), "agent").unwrap();
        let mode = std::fs::metadata(dir.path().join(FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
