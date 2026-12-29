//! What a run depended on: the engine, the operating system, and a SHA-256 hash
//! of every file the run read. Stored in `experiment.json` and in every run file, so a result
//! can be traced to the exact model and data that produced it, and a resumed experiment can
//! refuse to mix results from different inputs.

use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// A file a run depended on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HashedFile {
    /// As listed in the project (relative to the project folder, `/` separators), or the
    /// absolute path of a file outside it.
    pub path: String,
    /// `model`, `project`, `experiments`, `dictionary`, or a project file role (`input`,
    /// `code`, `config`).
    pub role: String,
    /// Lowercase hex SHA-256 of the file's bytes; `None` if the file was missing.
    pub sha256: Option<String>,
}

impl HashedFile {
    /// Hashes the file at `full` and records it under `path`; `logos.toml` (role `project`)
    /// as [`hash_project_file`] does.
    pub fn new(path: &str, role: &str, full: &Path) -> HashedFile {
        HashedFile {
            path: path.to_owned(),
            role: role.to_owned(),
            sha256: hash_for_role(role, full).ok(),
        }
    }
}

/// A file's hash as provenance records it for its role.
pub fn hash_for_role(role: &str, path: &Path) -> std::io::Result<String> {
    if role == "project" {
        hash_project_file(path)
    } else {
        hash_file(path)
    }
}

/// `logos.toml`'s hash for provenance: its bytes, leaving out the `[[authors]]` tables and
/// the `[publication]` table, so naming the authors after recording (as exporting replies
/// offers) or describing the model for publishing doesn't change the results' inputs. A file
/// with neither hashes as its bytes.
pub fn hash_project_file(path: &Path) -> std::io::Result<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return hash_file(path);
    };
    const NOT_INPUTS: [&str; 2] = ["authors", "publication"];
    match text.parse::<toml_edit::DocumentMut>() {
        Ok(mut doc) if NOT_INPUTS.iter().any(|k| doc.contains_key(k)) => {
            for k in NOT_INPUTS {
                doc.remove(k);
            }
            Ok(Sha256::digest(doc.to_string().as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect())
        }
        _ => hash_file(path),
    }
}

/// The lowercase hex SHA-256 of a file.
pub fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub logos_version: String,
    /// NetLogo's version for NetLogo runs; for native runs, Logos's label for the engine
    /// (`native-...`), which tells results of different engines apart. The file names it
    /// `netlogoVersion` for a NetLogo run and `engineVersion` for a native one ([`version_key`]).
    #[serde(flatten, with = "version_key")]
    pub netlogo_version: String,
    /// `netlogo` or `native`: the engine that ran. Results that don't record it have
    /// none; [`Provenance::engine_name`] works it out from `netlogo_version` then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// The tool whose language the model is written in (`NetLogo`), whichever engine ran it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The version of that tool the results are compatible with (NetLogo 7.0.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_version: Option<String>,
    /// For a native run: whether the model had NetLogo 7.0.4's reporter input bug
    /// (`netlogo` results have it, being NetLogo's). Results made before this was recorded
    /// have none, and had it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub netlogo_let_quirk: Option<bool>,
    pub bridge_version: String,
    pub java_version: String,
    pub java_vendor: String,
    /// `windows`, `macos` or `linux`, as Rust names them.
    pub os: String,
    pub arch: String,
    pub files: Vec<HashedFile>,
    /// Names of the secrets passed to the engine. Never their values.
    pub secrets: Vec<String>,
}

/// How [`Provenance::netlogo_version`] is stored: a native run's engine label isn't a NetLogo
/// version, so it is written as `engineVersion`. Files that wrote the label as
/// `netlogoVersion` still read.
pub(crate) mod version_key {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Key {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        netlogo_version: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        engine_version: Option<String>,
    }

    pub fn serialize<S: Serializer>(version: &str, s: S) -> Result<S::Ok, S::Error> {
        let native = crate::native::is_native_version(version);
        Key {
            netlogo_version: (!native).then(|| version.to_owned()),
            engine_version: native.then(|| version.to_owned()),
        }
        .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        let key = Key::deserialize(d)?;
        key.engine_version
            .or(key.netlogo_version)
            .ok_or_else(|| serde::de::Error::missing_field("netlogoVersion"))
    }
}

/// The NetLogo version the language and the results are those of.
pub const TOOL_VERSION: &str = "7.0.4";

/// Which engine ran, and which tool's language it ran, as results record them: the
/// provenance's `engine`, `tool` and `toolVersion` and the Parquet file's `logos.engine`,
/// `logos.tool` and `logos.toolVersion`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineIdentity {
    /// `netlogo` or `native`.
    pub engine: String,
    /// `NetLogo`.
    pub tool: String,
    pub tool_version: String,
}

impl EngineIdentity {
    /// From the version a run records: NetLogo's own, or Logos's label for the native engine.
    pub fn from_label(netlogo_version: &str) -> EngineIdentity {
        if crate::native::is_native_version(netlogo_version) {
            EngineIdentity {
                engine: "native".into(),
                tool: "NetLogo".into(),
                tool_version: TOOL_VERSION.into(),
            }
        } else {
            EngineIdentity {
                engine: "netlogo".into(),
                tool: "NetLogo".into(),
                tool_version: netlogo_version
                    .trim()
                    .trim_start_matches("NetLogo")
                    .trim()
                    .to_owned(),
            }
        }
    }
}

impl Provenance {
    /// Sets `engine`, `tool` and `toolVersion` from `netlogo_version`.
    pub fn with_engine(mut self) -> Provenance {
        let id = EngineIdentity::from_label(&self.netlogo_version);
        self.engine = Some(id.engine);
        self.tool = Some(id.tool);
        self.tool_version = Some(id.tool_version);
        self
    }

    /// The engine and tool the results name: the recorded ones, else those `netlogo_version`
    /// implies.
    pub fn engine_identity(&self) -> EngineIdentity {
        let mut id = EngineIdentity::from_label(&self.netlogo_version);
        if let Some(e) = &self.engine {
            id.engine = e.clone();
        }
        if let Some(t) = &self.tool {
            id.tool = t.clone();
        }
        if let Some(v) = &self.tool_version {
            id.tool_version = v.clone();
        }
        id
    }

    /// The engine that ran: the recorded one, else `native` when `netlogo_version` is a native
    /// label and `netlogo` when it isn't.
    pub fn engine_name(&self) -> String {
        self.engine_identity().engine
    }

    /// What differs between the provenance results were started with (`self`) and the
    /// current one, in ways that can change results: engine versions and file contents. The
    /// operating system, Java build and Logos version may differ; they are recorded per run.
    pub fn differences(&self, now: &Provenance) -> Vec<String> {
        let mut out = Vec::new();
        if self.netlogo_version != now.netlogo_version {
            let native = crate::native::is_native_version;
            let what = if native(&self.netlogo_version) || native(&now.netlogo_version) {
                "engine"
            } else {
                "NetLogo"
            };
            out.push(format!(
                "{what} {} then, {} now",
                self.netlogo_version, now.netlogo_version
            ));
        }
        let quirk = |p: &Provenance| p.netlogo_let_quirk.unwrap_or(true);
        if quirk(self) != quirk(now) {
            let word = |on: bool| if on { "on" } else { "off" };
            out.push(format!(
                "NetLogo's reporter input bug {} then, {} now",
                word(quirk(self)),
                word(quirk(now))
            ));
        }
        if self.bridge_version != now.bridge_version {
            out.push(format!(
                "bridge {} then, {} now",
                self.bridge_version, now.bridge_version
            ));
        }
        for f in &self.files {
            match now.files.iter().find(|g| g.path == f.path) {
                None => out.push(format!("{} is no longer part of the project", f.path)),
                Some(g) if g.sha256 != f.sha256 => out.push(match (&f.sha256, &g.sha256) {
                    (Some(_), None) => format!("{} is missing", f.path),
                    (None, Some(_)) => format!("{} was missing and now exists", f.path),
                    _ => format!("{} changed", f.path),
                }),
                Some(_) => {}
            }
        }
        for g in &now.files {
            if !self.files.iter().any(|f| f.path == g.path) {
                out.push(format!("{} was added to the project", g.path));
            }
        }
        out
    }
}

/// The per-run part of a run record; the run's settings, measurements, errors and step
/// count are in the bridge's result stored next to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRecord {
    pub run_number: u64,
    /// Local time with offset, RFC 3339.
    pub started: String,
    pub ended: String,
    /// The workspace (0-based) that ran it.
    pub worker: usize,
    /// The value of a `random-seed` setting, as BehaviorSpace writes it, when the experiment
    /// sets one. A seed the model sets in its own code is in the run's settings or not known.
    pub random_seed: Option<String>,
    /// The seed Logos gave the main random number generator before setup, when it set one
    /// (with recording or replay on, unless the experiment sets `random-seed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// The run's language model calls, when they were recorded or replayed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llm: Option<LlmRun>,
    /// The sampling design and 1-based row of the design table, when a design ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design: Option<DesignRun>,
    pub provenance: Provenance,
}

/// Which sampling design and row produced a run's parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignRun {
    pub method: String,
    pub row: u64,
}

/// What a run's language model calls were, for its run record.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmRun {
    /// `record` or `replay`.
    pub mode: String,
    /// The calls, in the results folder's `llm/run-NNNNNN.jsonl`.
    pub calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Calls answered from the experiment's cache (when caching is on).
    #[serde(default)]
    pub cached_calls: u64,
    /// Whether caching was on for the experiment.
    #[serde(default)]
    pub caching: bool,
    /// For a replay, the results folder it replayed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay_of: Option<String>,
    /// Python's `random` in the model's Python: Logos doesn't seed it, so it is
    /// unseeded unless the model seeds it itself.
    pub python_random: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provenance(files: Vec<HashedFile>) -> Provenance {
        Provenance {
            logos_version: "0.0.0".into(),
            netlogo_version: "7.0.4".into(),
            engine: None,
            tool: None,
            tool_version: None,
            netlogo_let_quirk: None,
            bridge_version: "0.0.0".into(),
            java_version: "17".into(),
            java_vendor: "x".into(),
            os: "windows".into(),
            arch: "x86_64".into(),
            files,
            secrets: vec!["OPENAI_API_KEY".into()],
        }
    }

    #[test]
    fn results_with_netlogos_reporter_input_bug_differ_from_results_without() {
        let mut then = provenance(Vec::new());
        // Results from before it was recorded had it.
        let mut now = then.clone();
        now.netlogo_let_quirk = Some(true);
        assert!(then.differences(&now).is_empty());
        then.netlogo_let_quirk = Some(true);
        now.netlogo_let_quirk = Some(false);
        assert_eq!(
            then.differences(&now),
            vec!["NetLogo's reporter input bug on then, off now"]
        );
    }

    #[test]
    fn the_engine_is_recorded_and_older_files_without_it_still_read() {
        let p = provenance(Vec::new()).with_engine();
        assert_eq!(p.engine.as_deref(), Some("netlogo"));
        assert_eq!(p.tool.as_deref(), Some("NetLogo"));
        assert_eq!(p.tool_version.as_deref(), Some("7.0.4"));
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["engine"], "netlogo");
        assert_eq!(json["toolVersion"], "7.0.4");
        // A file without the fields: they are absent, and the engine follows the version.
        let mut old = json;
        for k in ["engine", "tool", "toolVersion"] {
            old.as_object_mut().unwrap().remove(k);
        }
        let read: Provenance = serde_json::from_value(old).unwrap();
        assert_eq!(read.engine, None);
        assert_eq!(read.engine_name(), "netlogo");
        let mut native = provenance(Vec::new());
        native.netlogo_version = "native-0.1.0".into();
        assert_eq!(native.engine_name(), "native");
        let native = native.with_engine();
        assert_eq!(native.engine.as_deref(), Some("native"));
        assert_eq!(native.tool_version.as_deref(), Some("7.0.4"));
    }

    #[test]
    fn a_native_run_records_its_engine_label_as_engine_version() {
        let p = provenance(Vec::new());
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["netlogoVersion"], "7.0.4");
        assert!(json.get("engineVersion").is_none());
        let mut native = provenance(Vec::new());
        native.netlogo_version = "native-0.1.0".into();
        let native = native.with_engine();
        let mut json = serde_json::to_value(&native).unwrap();
        assert_eq!(json["engineVersion"], "native-0.1.0");
        assert!(json.get("netlogoVersion").is_none(), "{json}");
        assert_eq!(
            serde_json::from_value::<Provenance>(json.clone()).unwrap(),
            native
        );
        // A native run's file that wrote the label as `netlogoVersion`.
        let map = json.as_object_mut().unwrap();
        let label = map.remove("engineVersion").unwrap();
        map.insert("netlogoVersion".into(), label);
        let old: Provenance = serde_json::from_value(json).unwrap();
        assert_eq!(old.netlogo_version, "native-0.1.0");
        assert_eq!(old.engine_name(), "native");
    }

    #[test]
    fn authors_added_to_logos_toml_keep_its_hash() {
        let dir = std::env::temp_dir().join(format!("logos-authors-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("logos.toml");
        let text = "# my project\n[project]\nmodel = \"m.nlogox\"\n\n[[files]]\npath = \"a.csv\"\nrole = \"input\"\n";
        std::fs::write(&file, text).unwrap();
        let before = HashedFile::new("logos.toml", "project", &file);
        assert_eq!(
            before.sha256,
            hash_file(&file).ok(),
            "no authors: the bytes' hash"
        );
        // Authors added as logos-project writes them: the same hash.
        let mut doc: toml_edit::DocumentMut = text.parse().unwrap();
        let mut authors = toml_edit::ArrayOfTables::new();
        let mut a = toml_edit::Table::new();
        a.insert("name", toml_edit::value("Ada Lovelace"));
        a.insert("orcid", toml_edit::value("0000-0002-1825-0097"));
        authors.push(a);
        doc.insert("authors", toml_edit::Item::ArrayOfTables(authors));
        std::fs::write(&file, doc.to_string()).unwrap();
        assert_ne!(hash_file(&file).ok(), before.sha256);
        assert_eq!(HashedFile::new("logos.toml", "project", &file), before);
        // So does a description for publishing.
        let mut publication = toml_edit::Table::new();
        publication.insert("title", toml_edit::value("Commons"));
        publication.insert("license", toml_edit::value("MIT"));
        doc.insert("publication", toml_edit::Item::Table(publication));
        std::fs::write(&file, doc.to_string()).unwrap();
        assert_eq!(HashedFile::new("logos.toml", "project", &file), before);
        // Anything else that changes, changes it.
        std::fs::write(&file, doc.to_string().replace("a.csv", "b.csv")).unwrap();
        assert_ne!(HashedFile::new("logos.toml", "project", &file), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hashes_files_and_finds_changes() {
        let dir = std::env::temp_dir().join(format!("logos-provenance-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data = dir.join("data.txt");
        std::fs::write(&data, "abc").unwrap();
        let before = HashedFile::new("data/data.txt", "input", &data);
        assert_eq!(
            before.sha256.as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        std::fs::write(&data, "abd").unwrap();
        let after = HashedFile::new("data/data.txt", "input", &data);
        assert_ne!(before.sha256, after.sha256);
        let missing = HashedFile::new("data/gone.txt", "input", &dir.join("gone.txt"));
        assert_eq!(missing.sha256, None);

        let then = provenance(vec![before.clone(), missing.clone()]);
        assert!(then.differences(&then).is_empty());
        let mut now = provenance(vec![after, missing]);
        now.os = "linux".into();
        assert_eq!(then.differences(&now), vec!["data/data.txt changed"]);
        now.netlogo_version = "7.0.5".into();
        now.files.push(HashedFile {
            path: "x".into(),
            role: "code".into(),
            sha256: None,
        });
        assert_eq!(then.differences(&now).len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
