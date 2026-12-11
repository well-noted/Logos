//! The primitive tables of the extensions NetLogo 7.0.4 ships, as NetLogo's `engine.primitives`
//! gives them: each primitive's name, kind and syntax. They are saved in
//! `corpus/reference/extension-primitives.json`, a private test reference that
//! `crates/logos-syntax/tests/extensions.rs` compares Logos's own table of the extensions
//! (`crates/logos-syntax/src/extensions.txt`, written from their documentation) with.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test extension_tables -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// The library extensions recorded beside the bundled ones.
const LIBRARY: &[&str] = &["import-a"];

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/reference/extension-primitives.json")
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes corpus/reference/extension-primitives.json"]
fn record() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home.clone(), "7.0.4", jar)).expect("the bridge");
    // NetLogo keeps the extensions it ships in `extensions/.bundled`.
    let mut names: Vec<String> = std::fs::read_dir(home.join("extensions/.bundled"))
        .expect("the bundled extensions")
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    // Library extensions the Models Library uses, which NetLogo installs in the user's extensions
    // folder when a model asks for one (`fetch` is not installed, so the reference has none of it).
    names.extend(LIBRARY.iter().map(|n| n.to_string()));
    let mut rows: Vec<Json> = Vec::new();
    let mut loaded: Vec<String> = Vec::new();
    for name in &names {
        let Ok(t) = bridge.call(
            "engine.primitives",
            json!({ "extensions": [name] }),
            Duration::from_secs(120),
        ) else {
            continue;
        };
        rows.extend(
            t["primitives"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| p["extension"].as_str() == Some(name.as_str()))
                .cloned(),
        );
        loaded.push(name.clone());
    }
    let _ = bridge.shutdown();
    let out = json!({
        "netlogoVersion": "7.0.4",
        "extensions": loaded,
        "primitives": rows,
    });
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&out).unwrap() + "\n",
    )
    .unwrap();
}

/// Logos's own table reads models that use the bundled extensions and the library ones.
#[test]
fn the_builtin_table_has_the_bundled_extensions() {
    let language = logos_syntax::builtin::language();
    for name in [
        "table:make",
        "array:from-list",
        "nw:set-context",
        "gis:load-dataset",
        "import-a:pcolors",
        "fetch:user-file-async",
    ] {
        assert!(
            language.extension_commands.contains_key(name)
                || language.extension_reporters.contains_key(name),
            "{name}"
        );
    }
}
