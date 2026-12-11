//! Engine labels: what the native engine can say about a model.
//!
//! - **Verified**: the model is in the conformance suite (`corpus/conformance.toml`) and its
//!   file is the one the recordings were made from (same SHA-256 hash), so the native engine's
//!   runs are compared with NetLogo's recordings bit for bit.
//! - **Supported**: the native engine has every primitive the model uses. It is not compared
//!   with NetLogo.
//! - **NetLogo only**: the model uses a primitive or extension the native engine lacks. The
//!   label names them.
//!
//! The CLI (`logos check`), the app's Project page and the Models Library sweep
//! (`cargo xtask native-coverage`) all call this module.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

use logos_experiment::native::{PrimitiveTable, build_model, find_primitive_table};
use logos_nlogox::Nlogox;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// The conformance list, with each model's hash.
const CONFORMANCE: &str = include_str!("../../../corpus/conformance.toml");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Label {
    Verified,
    Supported,
    // `kebab-case` alone gives `net-logo-only`; the app spells it as one word.
    #[serde(rename = "netlogo-only")]
    NetLogoOnly,
}

impl Label {
    /// The name shown to people.
    pub fn name(self) -> &'static str {
        match self {
            Label::Verified => "Verified",
            Label::Supported => "Supported",
            Label::NetLogoOnly => "NetLogo only",
        }
    }
}

/// A label with its reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineLabel {
    pub label: Label,
    pub reason: String,
    /// For NetLogo only: the primitives the native engine lacks, lower case. An extension the
    /// primitive table doesn't have is listed as `name:`.
    pub missing: Vec<String>,
}

struct Conformance {
    netlogo: String,
    hashes: BTreeSet<String>,
}

fn conformance() -> &'static Conformance {
    static C: OnceLock<Conformance> = OnceLock::new();
    C.get_or_init(|| {
        let table: toml::Table = CONFORMANCE
            .parse()
            .expect("corpus/conformance.toml is valid TOML");
        Conformance {
            netlogo: table
                .get("netlogo")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_owned(),
            hashes: table
                .get("model")
                .and_then(|m| m.as_array())
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("sha256").and_then(|h| h.as_str()))
                .map(str::to_owned)
                .collect(),
        }
    })
}

/// The SHA-256 hash of some bytes, in lower case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            use std::fmt::Write as _;
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Whether these bytes are a conformance model as it was recorded.
pub fn is_verified_bytes(bytes: &[u8]) -> bool {
    conformance().hashes.contains(&sha256_hex(bytes))
}

/// Whether the file is a conformance model as it was recorded.
pub fn is_verified_file(file: &Path) -> bool {
    std::fs::read(file).is_ok_and(|b| is_verified_bytes(&b))
}

/// The label for a model, from what is known about it: whether it is a recorded conformance
/// model and which primitives the native engine lacks.
pub fn classify(verified: bool, missing: &[String]) -> EngineLabel {
    if !missing.is_empty() {
        let (core, extensions): (Vec<&String>, Vec<&String>) =
            missing.iter().partition(|m| !m.ends_with(':'));
        let mut parts = Vec::new();
        if !core.is_empty() {
            parts.push(format!(
                "the primitive{} {}",
                if core.len() == 1 { "" } else { "s" },
                join_code(&core)
            ));
        }
        if !extensions.is_empty() {
            parts.push(format!(
                "the extension{} {}",
                if extensions.len() == 1 { "" } else { "s" },
                join_code(
                    &extensions
                        .iter()
                        .map(|e| e.trim_end_matches(':'))
                        .collect::<Vec<_>>()
                )
            ));
        }
        return EngineLabel {
            label: Label::NetLogoOnly,
            reason: format!(
                "uses {}, which the native engine lacks; it runs on NetLogo",
                parts.join(" and ")
            ),
            missing: missing.to_vec(),
        };
    }
    if verified {
        EngineLabel {
            label: Label::Verified,
            reason: format!(
                "a conformance model, unchanged since it was recorded from NetLogo {}; the native \
                 engine matches the recordings",
                conformance().netlogo
            ),
            missing: Vec::new(),
        }
    } else {
        EngineLabel {
            label: Label::Supported,
            reason: "the native engine has every primitive it uses; it has not been compared \
                     with NetLogo"
                .into(),
            missing: Vec::new(),
        }
    }
}

fn join_code<S: AsRef<str>>(names: &[S]) -> String {
    names
        .iter()
        .map(|n| format!("`{}`", n.as_ref()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The extensions a primitive table defines: those in the file, or, for Logos's own table, the
/// ones its parser table lists (`logos_syntax::builtin::extension_names`, which the engine's
/// primitives are checked against, so the label and the engine cannot drift apart). Whether
/// the engine has each primitive of a known extension is found per primitive, by compiling.
fn known_extensions(table: &PrimitiveTable) -> BTreeSet<String> {
    let PrimitiveTable::File(path) = table else {
        return logos_syntax::builtin::extension_names()
            .into_iter()
            .map(|e| e.to_ascii_lowercase())
            .collect();
    };
    let Some(json) = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return BTreeSet::new();
    };
    let list = json.get("primitives").unwrap_or(&json);
    list.get("primitives")
        .unwrap_or(list)
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["extension"].as_str().map(str::to_ascii_lowercase))
        .collect()
}

/// The label for the model in `file`. The primitive table is the one the project would use
/// (`find_primitive_table`). `Err` says why the model couldn't be read at all.
pub fn label_for_file(file: &Path) -> Result<EngineLabel, String> {
    let table = find_primitive_table(file.parent().unwrap_or(Path::new(".")));
    let language = table.language().map_err(|e| e.to_string())?;
    let known = known_extensions(&table);
    let bytes = std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let nlogox = Nlogox::parse(text).map_err(|e| e.to_string())?;
    let unknown: Vec<String> = nlogox
        .code()
        .map(|code| {
            logos_syntax::structure_of([code.as_str()])
                .extensions
                .into_iter()
                .map(|e| e.to_ascii_lowercase())
                .filter(|e| !known.contains(e))
                .map(|e| format!("{e}:"))
                .collect()
        })
        .unwrap_or_default();
    let verified = is_verified_bytes(&bytes);
    // The compiler recurses as NetLogo's does; a deep model needs the large stack the engine's
    // own tests give it.
    let file = file.to_owned();
    let built = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            build_model(&language, &file, 0).map(|m| {
                m.unsupported()
                    .iter()
                    .map(|u| u.name.to_ascii_lowercase())
                    .collect::<BTreeSet<String>>()
            })
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "the model could not be compiled".to_owned())?;
    let mut missing: BTreeSet<String> = unknown.into_iter().collect();
    match built {
        Ok(found) => missing.extend(found),
        // A model with an extension the table lacks may not build at all; the extension is the
        // answer then.
        Err(_) if !missing.is_empty() => {}
        Err(e) => return Err(e.to_string()),
    }
    let missing: Vec<String> = missing.into_iter().collect();
    Ok(classify(verified, &missing))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
    }

    fn fire() -> std::path::PathBuf {
        corpus().join("conformance-models/Sample Models/Earth Science/Fire.nlogox")
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("logos-label-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_conformance_model_is_verified() {
        let label = label_for_file(&fire()).unwrap();
        assert_eq!(label.label, Label::Verified, "{label:?}");
        assert!(label.reason.contains("7.0.4"), "{}", label.reason);
    }

    #[test]
    fn the_same_model_with_one_edit_is_supported() {
        let dir = scratch("edit");
        let edited = dir.join("Fire.nlogox");
        let mut text = std::fs::read_to_string(fire()).unwrap();
        text.push('\n');
        std::fs::write(&edited, &text).unwrap();
        let label = label_for_file(&edited).unwrap();
        assert_eq!(label.label, Label::Supported, "{label:?}");
        assert!(label.missing.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_model_using_a_missing_primitive_is_netlogo_only_and_names_it() {
        let dir = scratch("hubnet-plot");
        let model = dir.join("Plot.nlogox");
        let mut text = std::fs::read_to_string(fire()).unwrap();
        // A procedure that makes a HubNet test client, which the native engine can't.
        let at = text.find("to setup").expect("Fire has a setup procedure");
        text.insert_str(
            at,
            "to client-plot
  __hubnet-create-client
end

",
        );
        std::fs::write(&model, &text).unwrap();
        let label = label_for_file(&model).unwrap();
        assert_eq!(label.label, Label::NetLogoOnly, "{label:?}");
        assert_eq!(label.missing, ["__hubnet-create-client"]);
        assert!(
            label.reason.contains("`__hubnet-create-client`"),
            "{}",
            label.reason
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The extensions the native engine runs are not called missing (FISHCODE: `csv`, `gis`
    /// and `time`; Small-Trade: `profiler`, `table`, `csv` and `nw`), and the label's list of
    /// known extensions is the parser's table, which the engine's primitives are checked
    /// against.
    #[test]
    fn extensions_the_engine_runs_are_not_netlogo_only() {
        let dir = scratch("extensions");
        let model = dir.join("Ext.nlogox");
        let mut text = std::fs::read_to_string(fire()).unwrap();
        let at = text.find("globals [").expect("Fire has globals");
        text.insert_str(at, "extensions [ csv gis time table profiler nw ]\n");
        let at = text.find("to setup").expect("Fire has a setup procedure");
        text.insert_str(
            at,
            "to use-them
  let rows csv:to-string [ [ 1 2 ] ]
  let t time:create \"2000-01-02\"
  let tb table:make
  profiler:start
  nw:set-context turtles links
  let ds gis:load-dataset \"none.shp\"
end

",
        );
        std::fs::write(&model, &text).unwrap();
        let label = label_for_file(&model).unwrap();
        assert_ne!(label.label, Label::NetLogoOnly, "{label:?}");
        assert!(label.missing.is_empty(), "{label:?}");
        let known = known_extensions(&PrimitiveTable::BuiltIn);
        for e in ["csv", "gis", "time", "table", "profiler", "nw"] {
            assert!(known.contains(e), "{e} is a known extension");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_primitives_and_extensions_are_named_in_the_reason() {
        let both = classify(false, &["tie".into(), "random-gamma".into(), "gis:".into()]);
        assert_eq!(both.label, Label::NetLogoOnly);
        assert!(
            both.reason.contains("the primitives `tie`, `random-gamma`"),
            "{}",
            both.reason
        );
        assert!(
            both.reason.contains("the extension `gis`"),
            "{}",
            both.reason
        );
        // A missing primitive beats a matching hash: the label never says Verified for a model
        // the engine can't run.
        assert_eq!(classify(true, &["tie".into()]).label, Label::NetLogoOnly);
        assert_eq!(classify(true, &[]).label, Label::Verified);
        assert_eq!(classify(false, &[]).label, Label::Supported);
    }

    #[test]
    fn labels_are_sent_as_the_app_spells_them() {
        let names: Vec<String> = [Label::Verified, Label::Supported, Label::NetLogoOnly]
            .into_iter()
            .map(|l| serde_json::to_string(&l).unwrap())
            .collect();
        // `app/src/state.ts` and `ENGINE_LABELS` in `app/src/project.tsx`.
        assert_eq!(
            names,
            [r#""verified""#, r#""supported""#, r#""netlogo-only""#]
        );
    }

    #[test]
    fn every_conformance_model_has_the_hash_of_its_recording() {
        if !corpus().join("reference/conformance/index.json").is_file() {
            eprintln!(
                "skipped: every_conformance_model_has_the_hash_of_its_recording: NetLogo \
                 7.0.4's recordings (corpus/reference/conformance) aren't in this tree; they \
                 aren't published yet"
            );
            return;
        }
        let table: toml::Table = CONFORMANCE.parse().unwrap();
        let models = table["model"].as_array().unwrap();
        assert_eq!(models.len(), 24);
        for m in models {
            let id = m["id"].as_str().unwrap();
            let hash = m["sha256"]
                .as_str()
                .unwrap_or_else(|| panic!("{id} has no sha256 in conformance.toml"));
            let rec =
                std::fs::read_to_string(corpus().join(format!("reference/conformance/{id}.json")))
                    .unwrap();
            let rec: serde_json::Value = serde_json::from_str(&rec).unwrap();
            assert_eq!(rec["model"]["sha256"], hash, "{id}");
        }
    }
}
