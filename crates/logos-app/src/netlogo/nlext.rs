//! The NetLogo extensions panel: NetLogo's own list of extensions,
//! where each one is installed, and installing or removing one with a click.
//!
//! Logos does what NetLogo 7.0's Extensions Manager does, so the two agree:
//! - the list is `libraries.conf` on the `7.0` branch of NetLogo-Libraries;
//! - an extension downloads from `extensions/<name>-<version>.zip` on that branch;
//! - it unpacks into the user's NetLogo folder (`%APPDATA%\NetLogo\7.0\extensions` on
//!   Windows, `~/Library/Application Support/NetLogo/7.0/extensions` on macOS,
//!   `~/.netlogo/7.0/extensions` elsewhere), and its version goes in `installed-libraries.conf`
//!   next to that folder.
//!
//! An extension can also go into the model's folder instead, as `<model folder>/<name>/`,
//! where NetLogo finds it for that model and the project carries it.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value};

/// The NetLogo-Libraries branch NetLogo 7.0.4 reads.
pub const LIBRARY_URL: &str = "https://raw.githubusercontent.com/NetLogo/NetLogo-Libraries/7.0";
/// Overrides [`LIBRARY_URL`], for tests.
pub const LIBRARY_URL_ENV: &str = "LOGOS_NETLOGO_LIBRARY_URL";
/// Overrides the user's NetLogo folder (`.../NetLogo/7.0`), for tests.
pub const USER_DIR_ENV: &str = "LOGOS_NETLOGO_USER_DIR";
/// The largest download accepted.
const MAX_DOWNLOAD: u64 = 400 * 1024 * 1024;

/// One extension in NetLogo's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub name: String,
    pub code_name: String,
    pub short_description: String,
    pub long_description: String,
    pub version: String,
    pub homepage: String,
    pub min_netlogo_version: Option<String>,
}

/// Where a copy of an extension is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// Comes with NetLogo (`extensions/.bundled`).
    Bundled,
    /// In NetLogo's own `extensions` folder.
    Netlogo,
    /// In the user's NetLogo folder, where the Extensions Manager installs.
    User,
    /// In the model's folder.
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub place: Place,
    pub path: PathBuf,
    /// The version NetLogo or Logos recorded at install, for the user folder only.
    pub version: Option<String>,
}

/// The folders searched for an extension.
#[derive(Debug, Clone, Default)]
pub struct Folders {
    pub netlogo_home: Option<PathBuf>,
    /// The user's `extensions` folder.
    pub user: Option<PathBuf>,
    pub model: Option<PathBuf>,
}

impl Folders {
    pub fn dir(&self, place: Place) -> Option<PathBuf> {
        match place {
            Place::Bundled => self
                .netlogo_home
                .as_ref()
                .map(|h| h.join("extensions").join(".bundled")),
            Place::Netlogo => self.netlogo_home.as_ref().map(|h| h.join("extensions")),
            Place::User => self.user.clone(),
            Place::Model => self.model.clone(),
        }
    }

    /// Every copy of `code`, in the order NetLogo would look for it: the model's folder first.
    pub fn find(&self, code: &str, recorded: &BTreeMap<String, String>) -> Vec<Found> {
        [Place::Model, Place::User, Place::Netlogo, Place::Bundled]
            .into_iter()
            .filter_map(|place| {
                let dir = self.dir(place)?.join(code);
                dir.join(format!("{code}.jar")).is_file().then(|| Found {
                    place,
                    version: (place == Place::User)
                        .then(|| recorded.get(code).cloned())
                        .flatten(),
                    path: dir,
                })
            })
            .collect()
    }
}

/// The user's NetLogo 7.0 folder, as NetLogo computes it.
pub fn user_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os(USER_DIR_ENV) {
        return Some(PathBuf::from(d));
    }
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?).join("NetLogo")
    } else {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support/NetLogo")
        } else {
            home.join(".netlogo")
        }
    };
    Some(base.join("7.0"))
}

pub fn library_url() -> String {
    std::env::var(LIBRARY_URL_ENV).unwrap_or_else(|_| LIBRARY_URL.to_owned())
}

/// A code name NetLogo could use as a folder name, and nothing that leaves the folder.
pub fn valid_code_name(code: &str) -> bool {
    !code.is_empty()
        && !code.starts_with('.')
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Reads NetLogo's list of extensions.
pub fn parse_catalog(text: &str) -> Result<Vec<CatalogEntry>, String> {
    let root = parse_hocon(text)?;
    let list = root
        .get("extensions")
        .and_then(Value::as_array)
        .ok_or("the list has no extensions")?;
    let text_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let mut out = Vec::new();
    for v in list {
        let (Some(code_name), Some(version)) = (text_of(v, "codeName"), text_of(v, "version"))
        else {
            continue;
        };
        if !valid_code_name(&code_name) {
            continue;
        }
        out.push(CatalogEntry {
            name: text_of(v, "name").unwrap_or_else(|| code_name.clone()),
            short_description: text_of(v, "shortDescription").unwrap_or_default(),
            long_description: text_of(v, "longDescription").unwrap_or_default(),
            homepage: text_of(v, "homepage").unwrap_or_default(),
            min_netlogo_version: text_of(v, "minNetLogoVersion"),
            code_name,
            version,
        });
    }
    Ok(out)
}

pub fn download_url(base: &str, e: &CatalogEntry) -> String {
    format!("{base}/extensions/{}-{}.zip", e.code_name, e.version)
}

/// The versions in `installed-libraries.conf`, by code name.
pub fn recorded_versions(user_dir: &Path) -> BTreeMap<String, String> {
    let Ok(text) = std::fs::read_to_string(user_dir.join("installed-libraries.conf")) else {
        return BTreeMap::new();
    };
    let Ok(root) = parse_hocon(&text) else {
        return BTreeMap::new();
    };
    root.get("extensions")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| {
                    let ver = v.get("installedVersion")?.as_str()?;
                    Some((k.clone(), ver.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Records an install (`Some(version)`) or a removal in `installed-libraries.conf`, keeping the
/// rest of the file. The file is written as JSON, which is also HOCON, as NetLogo writes it.
pub fn record(user_dir: &Path, code: &str, version: Option<&str>) -> std::io::Result<()> {
    let path = user_dir.join("installed-libraries.conf");
    let mut root = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| parse_hocon(&t).ok())
        .unwrap_or_else(|| Value::Object(Map::new()));
    if !root.is_object() {
        root = Value::Object(Map::new());
    }
    let obj = root.as_object_mut().unwrap();
    let exts = obj
        .entry("extensions")
        .or_insert_with(|| Value::Object(Map::new()));
    if !exts.is_object() {
        *exts = Value::Object(Map::new());
    }
    let exts = exts.as_object_mut().unwrap();
    match version {
        Some(v) => {
            exts.insert(
                code.to_owned(),
                serde_json::json!({ "installedVersion": v }),
            );
        }
        None => {
            exts.remove(code);
        }
    }
    std::fs::create_dir_all(user_dir)?;
    std::fs::write(&path, serde_json::to_string_pretty(&root).unwrap() + "\n")
}

/// Downloads a file, up to [`MAX_DOWNLOAD`] bytes.
pub fn download(url: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .build()
        .into();
    let mut resp = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    resp.body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD)
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))
}

/// Unpacks an extension's zip into `<parent>/<code>`, replacing any copy there. The zip must
/// hold `<code>.jar`, at its top or inside one folder named `<code>`.
pub fn install_zip(bytes: &[u8], code: &str, parent: &Path) -> Result<PathBuf, String> {
    if !valid_code_name(code) {
        return Err(format!("\"{code}\" isn't an extension name"));
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("the download isn't a zip file: {e}"))?;
    let jar = format!("{code}.jar");
    let mut names = Vec::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = f.enclosed_name() else {
            return Err("the zip has a file outside its folder".to_owned());
        };
        names.push(name);
    }
    let prefix = if names.iter().any(|n| n == Path::new(&jar)) {
        PathBuf::new()
    } else if names.iter().any(|n| n == &Path::new(code).join(&jar)) {
        PathBuf::from(code)
    } else {
        return Err(format!("the zip has no {jar}"));
    };
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let staging = parent.join(format!(".{code}.installing"));
    let _ = std::fs::remove_dir_all(&staging);
    let mut unpack = || -> Result<(), String> {
        for (i, name) in names.iter().enumerate() {
            let Ok(rel) = name.strip_prefix(&prefix) else {
                continue;
            };
            if rel.as_os_str().is_empty() {
                continue;
            }
            let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
            let out = staging.join(rel);
            if f.is_dir() {
                std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
                continue;
            }
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut data = Vec::new();
            f.read_to_end(&mut data).map_err(|e| e.to_string())?;
            std::fs::write(&out, data).map_err(|e| format!("{}: {e}", out.display()))?;
        }
        Ok(())
    };
    if let Err(e) = unpack() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    let dest = parent.join(code);
    if dest.exists() {
        std::fs::remove_dir_all(&dest).map_err(|e| {
            let _ = std::fs::remove_dir_all(&staging);
            format!(
                "{} couldn't be replaced (is NetLogo using it?): {e}",
                dest.display()
            )
        })?;
    }
    std::fs::rename(&staging, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(dest)
}

/// Removes `<parent>/<code>`, only if it holds the extension's jar.
pub fn remove(code: &str, parent: &Path) -> Result<(), String> {
    if !valid_code_name(code) {
        return Err(format!("\"{code}\" isn't an extension name"));
    }
    let dir = parent.join(code);
    if !dir.join(format!("{code}.jar")).is_file() {
        return Err(format!("{} holds no {code}.jar", dir.display()));
    }
    std::fs::remove_dir_all(&dir).map_err(|e| {
        format!(
            "{} couldn't be removed (is NetLogo using it?): {e}",
            dir.display()
        )
    })
}

// ---- HOCON ------------------------------------------------------------------------------------

/// Reads the part of HOCON that NetLogo's library files use: objects and arrays with `:` or
/// `=`, optional commas, quoted, triple-quoted and unquoted strings, dotted keys, and `#` and
/// `//` comments. Numbers and `true`/`false` stay text.
pub fn parse_hocon(text: &str) -> Result<Value, String> {
    let mut p = Hocon {
        s: text.as_bytes(),
        i: 0,
    };
    p.skip();
    let v = if p.peek() == Some(b'{') {
        p.i += 1;
        p.object(Some(b'}'))?
    } else {
        p.object(None)?
    };
    p.skip();
    if p.i < p.s.len() {
        return Err(p.error("text after the end"));
    }
    Ok(v)
}

struct Hocon<'a> {
    s: &'a [u8],
    i: usize,
}

impl Hocon<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn error(&self, what: &str) -> String {
        let line = self.s[..self.i.min(self.s.len())]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
            + 1;
        format!("line {line}: {what}")
    }

    /// Skips white space, newlines, commas and comments.
    fn skip(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() || b == b',' {
                self.i += 1;
            } else if b == b'#' || (b == b'/' && self.s.get(self.i + 1) == Some(&b'/')) {
                while self.peek().is_some_and(|b| b != b'\n') {
                    self.i += 1;
                }
            } else {
                break;
            }
        }
    }

    fn object(&mut self, close: Option<u8>) -> Result<Value, String> {
        let mut map = Map::new();
        loop {
            self.skip();
            match self.peek() {
                None if close.is_none() => return Ok(Value::Object(map)),
                None => return Err(self.error("missing }")),
                Some(b) if Some(b) == close => {
                    self.i += 1;
                    return Ok(Value::Object(map));
                }
                _ => {}
            }
            let path = self.key()?;
            self.skip_inline();
            match self.peek() {
                Some(b':' | b'=') => self.i += 1,
                Some(b'{') => {}
                _ => return Err(self.error("expected : or =")),
            }
            self.skip_inline();
            let v = self.value()?;
            insert(&mut map, &path, v);
        }
    }

    fn skip_inline(&mut self) {
        while self.peek().is_some_and(|b| b == b' ' || b == b'\t') {
            self.i += 1;
        }
    }

    /// A key, split at dots outside quotes.
    fn key(&mut self) -> Result<Vec<String>, String> {
        let mut parts = vec![String::new()];
        loop {
            match self.peek() {
                Some(b'"') => {
                    let s = self.quoted()?;
                    parts.last_mut().unwrap().push_str(&s);
                }
                Some(b'.') => {
                    self.i += 1;
                    parts.push(String::new());
                }
                Some(b) if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' => {
                    parts.last_mut().unwrap().push(b as char);
                    self.i += 1;
                }
                _ => break,
            }
        }
        if parts.iter().any(String::is_empty) {
            return Err(self.error("expected a key"));
        }
        Ok(parts)
    }

    fn value(&mut self) -> Result<Value, String> {
        match self.peek() {
            Some(b'{') => {
                self.i += 1;
                self.object(Some(b'}'))
            }
            Some(b'[') => {
                self.i += 1;
                let mut items = Vec::new();
                loop {
                    self.skip();
                    match self.peek() {
                        None => return Err(self.error("missing ]")),
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Value::Array(items));
                        }
                        _ => items.push(self.value()?),
                    }
                }
            }
            Some(b'"') if self.s[self.i..].starts_with(b"\"\"\"") => {
                self.i += 3;
                let start = self.i;
                let rel = self.s[start..]
                    .windows(3)
                    .position(|w| w == b"\"\"\"")
                    .ok_or_else(|| self.error("missing \"\"\""))?;
                let mut end = start + rel;
                // Quotes just before the closing three belong to the text.
                while self.s.get(end + 3) == Some(&b'"') {
                    end += 1;
                }
                self.i = end + 3;
                Ok(Value::String(
                    String::from_utf8_lossy(&self.s[start..end]).into_owned(),
                ))
            }
            Some(b'"') => Ok(Value::String(self.quoted()?)),
            Some(_) => {
                let start = self.i;
                while let Some(b) = self.peek() {
                    if matches!(b, b'\n' | b',' | b'}' | b']' | b'#')
                        || (b == b'/' && self.s.get(self.i + 1) == Some(&b'/'))
                    {
                        break;
                    }
                    self.i += 1;
                }
                let t = String::from_utf8_lossy(&self.s[start..self.i])
                    .trim()
                    .to_owned();
                if t.is_empty() {
                    return Err(self.error("expected a value"));
                }
                Ok(if t == "null" {
                    Value::Null
                } else {
                    Value::String(t)
                })
            }
            None => Err(self.error("expected a value")),
        }
    }

    /// A JSON-style quoted string.
    fn quoted(&mut self) -> Result<String, String> {
        let start = self.i;
        self.i += 1;
        while let Some(b) = self.peek() {
            match b {
                b'\\' => self.i += 2,
                b'"' => {
                    self.i += 1;
                    let raw = std::str::from_utf8(&self.s[start..self.i])
                        .map_err(|_| self.error("text isn't UTF-8"))?;
                    return serde_json::from_str(raw).map_err(|_| self.error("bad string"));
                }
                b'\n' => break,
                _ => self.i += 1,
            }
        }
        Err(self.error("missing \""))
    }
}

/// Sets `path` in `map`; objects under the same key merge, as in HOCON.
fn insert(map: &mut Map<String, Value>, path: &[String], v: Value) {
    let (first, rest) = path.split_first().unwrap();
    if rest.is_empty() {
        match (map.get_mut(first), v) {
            (Some(Value::Object(old)), Value::Object(new)) => {
                for (k, v) in new {
                    insert(old, std::slice::from_ref(&k), v);
                }
            }
            (_, v) => {
                map.insert(first.clone(), v);
            }
        }
        return;
    }
    let child = map
        .entry(first.clone())
        .or_insert_with(|| Value::Object(Map::new()));
    if !child.is_object() {
        *child = Value::Object(Map::new());
    }
    insert(child.as_object_mut().unwrap(), rest, v);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const CATALOG: &str = r#"
extensions: [
  {
    name: "Array"
    codeName: "array"
    shortDescription: "Fixed-size arrays for performance"
    longDescription: """Arrays are "mutable".

Second paragraph."""
    version: "1.2.1"
    homepage: "https://docs.netlogo.org/array.html"
  }
  {
    name: "Rnd", codeName: "rnd", shortDescription: "Random", longDescription: "",
    version: "3.1.1", homepage: "https://docs.netlogo.org/rnd.html" // a comment
    minNetLogoVersion: "NetLogo 6.3.0"
  }
  # one with no version is left out
  { name: "Broken", codeName: "broken" }
]
"#;

    #[test]
    fn reads_the_catalog() {
        let c = parse_catalog(CATALOG).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].code_name, "array");
        assert_eq!(
            c[0].long_description,
            "Arrays are \"mutable\".\n\nSecond paragraph."
        );
        assert_eq!(c[1].min_netlogo_version.as_deref(), Some("NetLogo 6.3.0"));
        assert_eq!(
            download_url(LIBRARY_URL, &c[1]),
            "https://raw.githubusercontent.com/NetLogo/NetLogo-Libraries/7.0/extensions/rnd-3.1.1.zip"
        );
    }

    #[test]
    fn reads_dotted_keys_and_json() {
        let v =
            parse_hocon("extensions.\"rnd\".installedVersion = \"3.1.1\"\na { b = 1 }\na.c = x y")
                .unwrap();
        assert_eq!(v["extensions"]["rnd"]["installedVersion"], "3.1.1");
        assert_eq!(v["a"]["b"], "1");
        assert_eq!(v["a"]["c"], "x y");
        let j = parse_hocon(r#"{ "extensions" : { "gis" : { "installedVersion" : "2.0" } } }"#)
            .unwrap();
        assert_eq!(j["extensions"]["gis"]["installedVersion"], "2.0");
        assert!(parse_hocon("a = [1, 2").is_err());
    }

    #[test]
    fn records_installs_and_keeps_other_entries() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("installed-libraries.conf"),
            "extensions { \"gis\" { installedVersion = \"2.0\" } }\nmodels { x = 1 }\n",
        )
        .unwrap();
        record(dir.path(), "rnd", Some("3.1.1")).unwrap();
        let v = recorded_versions(dir.path());
        assert_eq!(v.get("rnd").map(String::as_str), Some("3.1.1"));
        assert_eq!(v.get("gis").map(String::as_str), Some("2.0"));
        record(dir.path(), "gis", None).unwrap();
        let v = recorded_versions(dir.path());
        assert!(!v.contains_key("gis"));
        let text = std::fs::read_to_string(dir.path().join("installed-libraries.conf")).unwrap();
        assert!(text.contains("\"models\""), "{text}");
    }

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn installs_finds_and_removes() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user/extensions");
        let model = dir.path().join("model");
        let home = dir.path().join("netlogo");
        std::fs::create_dir_all(home.join("extensions/.bundled/gis")).unwrap();
        std::fs::write(home.join("extensions/.bundled/gis/gis.jar"), b"jar").unwrap();

        // Flat, as NetLogo-Libraries' zips are.
        let flat = zip_of(&[("rnd.jar", b"jar"), ("lib/dep.jar", b"dep")]);
        let at = install_zip(&flat, "rnd", &user).unwrap();
        assert!(at.join("rnd.jar").is_file() && at.join("lib/dep.jar").is_file());
        // One folder named after the extension.
        let nested = zip_of(&[("rnd/rnd.jar", b"jar2"), ("rnd/README.md", b"r")]);
        install_zip(&nested, "rnd", &model).unwrap();
        assert!(model.join("rnd/README.md").is_file());
        // Replacing keeps nothing from the old copy.
        install_zip(&zip_of(&[("rnd.jar", b"new")]), "rnd", &user).unwrap();
        assert!(!user.join("rnd/lib").exists());

        let folders = Folders {
            netlogo_home: Some(home),
            user: Some(user.clone()),
            model: Some(model.clone()),
        };
        let rec = BTreeMap::from([("rnd".to_owned(), "3.1.1".to_owned())]);
        let found = folders.find("rnd", &rec);
        assert_eq!(
            found.iter().map(|f| f.place).collect::<Vec<_>>(),
            [Place::Model, Place::User]
        );
        assert_eq!(found[1].version.as_deref(), Some("3.1.1"));
        assert_eq!(folders.find("gis", &rec)[0].place, Place::Bundled);

        remove("rnd", &model).unwrap();
        assert!(!model.join("rnd").exists());
        assert!(remove("rnd", &model).is_err());
    }

    #[test]
    fn refuses_bad_zips_and_names() {
        let dir = tempfile::tempdir().unwrap();
        assert!(install_zip(&zip_of(&[("other.jar", b"x")]), "rnd", dir.path()).is_err());
        assert!(install_zip(b"not a zip", "rnd", dir.path()).is_err());
        assert!(install_zip(&zip_of(&[("../evil.jar", b"x")]), "rnd", dir.path()).is_err());
        assert!(install_zip(&zip_of(&[("x.jar", b"x")]), "../x", dir.path()).is_err());
        assert!(!valid_code_name(".hidden") && valid_code_name("view2.5d"));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
