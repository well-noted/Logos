use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::*;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Source files under `dir`, recursively, with `ext`.
fn sources(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            if !matches!(
                p.file_name().and_then(|n| n.to_str()),
                Some("tests" | "node_modules" | "target")
            ) {
                sources(&p, ext, out);
            }
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

/// A Rust source up to its unit tests, which hold made-up names on purpose.
fn without_tests(text: &str) -> &str {
    text.find("#[cfg(test)]").map_or(text, |i| &text[..i])
}

fn rust_sources() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for e in std::fs::read_dir(repo().join("crates")).unwrap().flatten() {
        let src = e.path().join("src");
        if src.is_dir() {
            sources(&src, "rs", &mut files);
        }
    }
    files
        .into_iter()
        .map(|p| {
            let t = std::fs::read_to_string(&p).unwrap();
            (p, without_tests(&t).to_owned())
        })
        .collect()
}

fn netlogo() -> &'static [Feature] {
    table(Target::NetLogo)
}

/// Edit capabilities that add nothing Logos-only to a model: they change NetLogo's own
/// parts (the code, the Info tab, widgets, BehaviorSpace experiments), or a notebook or
/// recorded replies, which are files of the project and not of the model.
const NETLOGO_EDITS: &[&str] = &[
    "model.set_code",
    "model.replace_in_code",
    "model.set_procedure",
    "model.set_info",
    // Plain NetLogo put in the model's code (equation.apply adds nothing Logos-only).
    "equation.apply",
    "model.add_widget",
    "model.set_widget_attribute",
    "model.delete_widget",
    "experiment.set_attribute",
    "experiment.set_text",
    "experiment.set_metrics",
    "experiment.set_values",
    "experiment.set_stepped",
    "experiment.remove_variable",
    "experiment.duplicate",
    "experiment.delete",
    "notebook.add_cell",
    "notebook.delete_cell",
    "notebook.generate",
    "notebook.move_cell",
    "notebook.set_cell",
    // A file of replies and a results folder: files of the project, not of the model.
    "experiment.export_replies",
    "experiment.import_replies",
    // A publishing package (under `llm-and-publishing`): folders beside the model.
    "publish.package",
];

#[test]
fn every_capability_that_edits_a_model_has_a_row_or_adds_nothing() {
    let named: BTreeSet<&str> = netlogo()
        .iter()
        .flat_map(|f| f.capabilities.iter().copied())
        .collect();
    let table = crate::entries();
    let mut missing = Vec::new();
    for e in &table {
        let i = &e.info;
        if i.categories.contains(&crate::Category::Edit)
            && !named.contains(i.name.as_str())
            && !NETLOGO_EDITS.contains(&i.name.as_str())
        {
            missing.push(i.name.clone());
        }
    }
    assert!(
        missing.is_empty(),
        "capabilities that edit a model with no row in the export's feature table (or in \
             NETLOGO_EDITS, if they add nothing Logos-only): {missing:?}"
    );
    // Every capability a row names exists.
    for n in named.iter().chain(NETLOGO_EDITS) {
        // A `llm-and-publishing` capability exists only in a build with the feature.
        if !cfg!(feature = "llm-and-publishing")
            && crate::llm_and_publishing::gated_names().contains(n)
        {
            continue;
        }
        assert!(
            table.iter().any(|e| e.info.name == *n),
            "{n} is not a capability"
        );
    }
}

/// Tags that never reach a model NetLogo sees as a feature: the export's own blocks, and
/// the lines Watch the flow prints from a run-only copy of the code that is never saved.
const NOT_FEATURES: &[&str] = &["block", "disabled", "end", "flow"];

#[test]
fn every_comment_tag_logos_writes_has_a_row() {
    let mut files = Vec::new();
    for e in std::fs::read_dir(repo().join("crates")).unwrap().flatten() {
        let src = e.path().join("src");
        if src.is_dir() {
            sources(&src, "rs", &mut files);
            sources(&src, "nls", &mut files);
        }
    }
    sources(&repo().join("app/src"), "ts", &mut files);
    let mut tags = BTreeSet::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let text = without_tests(&text);
        let mut rest = text;
        while let Some(i) = rest.find("@logos") {
            rest = &rest[i + "@logos".len()..];
            let Some(after) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('-')) else {
                continue;
            };
            let tag: String = after
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || *c == '-')
                .collect();
            if !tag.is_empty() {
                tags.insert(tag);
            }
        }
    }
    assert!(
        tags.contains("section") && tags.contains("overlay"),
        "{tags:?}"
    );
    let rows: BTreeSet<&str> = netlogo()
        .iter()
        .flat_map(|f| f.tags.iter().copied())
        .collect();
    let missing: Vec<&String> = tags
        .iter()
        .filter(|t| !rows.contains(t.as_str()) && !NOT_FEATURES.contains(&t.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "comment tags Logos writes with no row in the export's feature table: {missing:?}"
    );
}

/// The pattern of a file name: `*` for each `{...}` or `<...>` part.
fn pattern(name: &str) -> String {
    let mut out = String::new();
    let mut skip = None;
    for c in name.chars() {
        match (skip, c) {
            (None, '{') => skip = Some('}'),
            (None, '<') => skip = Some('>'),
            (Some(close), c) if c == close => {
                skip = None;
                out.push('*');
            }
            (Some(_), _) => {}
            (None, c) => out.push(c),
        }
    }
    out
}

/// Files Logos names that aren't part of a model: an IDE extension's manifest (in the
/// extension's folder), the helper that tags LLM calls (in Logos's settings folder), a
/// notebook saved as a web page, and model files themselves (a converted model, the app's
/// recovery copies).
const NOT_MODEL_FILES: &[&str] = &["logos-ext.toml", "logos_tag.py", "*.html", "*.nlogox"];
/// Files only a build with the `llm-and-publishing` feature writes, and whose rows only it has: the
/// ODD kept as data.
#[cfg(not(feature = "llm-and-publishing"))]
const PHASE_7_FILES: &[&str] = &["*.odd.json"];
#[cfg(feature = "llm-and-publishing")]
const PHASE_7_FILES: &[&str] = &[];

#[test]
fn every_file_logos_writes_beside_a_model_has_a_row() {
    let exts = [".nls", ".toml", ".py", ".json", ".nlogox", ".html"];
    let mut found = BTreeSet::new();
    for (_, text) in rust_sources() {
        for opening in ["\"logos", "\"{"] {
            let mut rest = text.as_str();
            while let Some(i) = rest.find(opening) {
                rest = &rest[i + 1..];
                let Some(end) = rest.find('"') else { break };
                let lit = &rest[..end];
                if lit.contains(char::is_whitespace) || !exts.iter().any(|e| lit.ends_with(e)) {
                    continue;
                }
                // A Logos file, a file named after the model, or an included file.
                let model_named = lit.starts_with("{stem}.") || lit.starts_with("{}.{");
                let logos = lit.starts_with("logos")
                    && lit
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
                let include = lit.starts_with('{') && lit.ends_with(".nls");
                if model_named || logos || include {
                    found.insert(pattern(lit));
                }
            }
        }
    }
    for f in [
        "logos.toml",
        "logos-time.nls",
        "*.flow.json",
        "*.experiments.toml",
    ] {
        assert!(found.contains(f), "the scan missed {f}: {found:?}");
    }
    let rows: BTreeSet<String> = netlogo()
        .iter()
        .flat_map(|f| f.files.iter().map(|n| pattern(n)))
        .collect();
    let missing: Vec<&String> = found
        .iter()
        .filter(|f| {
            !rows.contains(f.as_str())
                && !NOT_MODEL_FILES.contains(&f.as_str())
                && !PHASE_7_FILES.contains(&f.as_str())
        })
        .collect();
    assert!(
        missing.is_empty(),
        "files Logos writes beside a model with no row in the export's feature table: \
             {missing:?}"
    );
}

/// Logos's own extensions, which no NetLogo ships.
const LOGOS_ONLY: &[&str] = &["landscape:", "multiplex:"];

/// Every name NetLogo 7.0.4 as it ships knows: its Dictionary (with each primitive's other
/// names) and its bundled extensions.
fn netlogo_names() -> BTreeSet<String> {
    let src = repo().join("crates/logos-syntax/src");
    let mut known = BTreeSet::new();
    for table in ["builtin.txt", "extensions.txt"] {
        for line in std::fs::read_to_string(src.join(table)).unwrap().lines() {
            let line = line.split('#').next().unwrap_or("");
            let words: Vec<&str> = line.split_whitespace().collect();
            if words.first().is_none_or(|w| w.starts_with('[')) {
                continue;
            }
            for w in words
                .iter()
                .take_while(|w| !matches!(**w, "command" | "reporter"))
            {
                // `fetch` is a library extension that NetLogo 7.0.4 doesn't ship, and so
                // is `llm`, which the native engine runs with the `llm-and-publishing` feature;
                // and no NetLogo has Logos's own extensions
                let library = w.starts_with("fetch:")
                    || (cfg!(feature = "llm-and-publishing") && w.starts_with("llm:"))
                    || LOGOS_ONLY.iter().any(|e| w.starts_with(e));
                if !library {
                    known.insert(w.to_ascii_lowercase());
                }
            }
        }
    }
    known
}

/// The names in the native engine's primitive tables (`NAMES: &[(&str, ...)]`).
fn native_names() -> Vec<String> {
    let mut files = Vec::new();
    sources(
        &repo().join("crates/logos-engine-native/src/prims"),
        "rs",
        &mut files,
    );
    let mut names = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(f).unwrap();
        let mut inside = false;
        for line in text.lines() {
            let t = line.trim_start();
            if (t.starts_with("const ") || t.starts_with("pub const "))
                && t.contains("NAMES")
                && t.contains(": &[(&str")
            {
                inside = true;
            } else if inside && t.starts_with("];") {
                inside = false;
            } else if inside
                && let Some(rest) = t.strip_prefix("(\"")
                && let Some(end) = rest.find('"')
            {
                names.push(rest[..end].to_ascii_lowercase());
            }
        }
    }
    names
}

#[test]
fn every_native_only_primitive_has_a_row() {
    let known = netlogo_names();
    let native = native_names();
    // The scan reads the tables; a change in how they are written must not empty it.
    assert!(native.len() > 700, "{} native names", native.len());
    let rows: BTreeSet<&str> = netlogo()
        .iter()
        .flat_map(|f| f.extensions.iter().copied())
        .collect();
    let mut missing = BTreeSet::new();
    let mut used = BTreeSet::new();
    for n in &native {
        if known.contains(n) {
            continue;
        }
        match n.split_once(':') {
            Some((ext, _)) if rows.contains(ext) => {
                used.insert(ext.to_owned());
            }
            _ => {
                missing.insert(n.clone());
            }
        }
    }
    assert!(
        missing.is_empty(),
        "primitives the native engine runs and NetLogo 7.0.4 doesn't ship, with no row in \
             the export's feature table: {missing:?}"
    );
    // A row for an extension NetLogo ships, or one the engine doesn't have, is stale.
    let stale: Vec<&&str> = rows.iter().filter(|r| !used.contains(**r)).collect();
    assert!(
        stale.is_empty(),
        "rows for extensions NetLogo ships: {stale:?}"
    );
}

#[test]
fn ids_are_unique_and_rules_fit() {
    let mut ids = BTreeSet::new();
    for f in netlogo() {
        assert!(ids.insert(f.id), "{} twice", f.id);
        // A disabled feature is put back; a carried one is read as it is or restored.
        match f.export {
            ExportRule::Disable => assert_eq!(f.import, ImportRule::Reenable, "{}", f.id),
            ExportRule::CarryBlock => {
                assert_eq!(f.import, ImportRule::RestoreFiles, "{}", f.id)
            }
            ExportRule::Translate => assert_eq!(f.import, ImportRule::Recognize, "{}", f.id),
            _ => assert_eq!(f.import, ImportRule::AsIs, "{}", f.id),
        }
        if matches!(f.export, ExportRule::Disable | ExportRule::Require) {
            assert!(!f.extensions.is_empty(), "{}", f.id);
        }
        // Only a kept feature says what the target needs.
        assert_eq!(
            f.export == ExportRule::Require,
            !f.needs.is_empty(),
            "{}",
            f.id
        );
    }
}

#[test]
fn disabling_fetch_keeps_the_rest() {
    let fetch = feature(Target::NetLogo, "fetch").unwrap();
    let code = "extensions [ csv fetch ]\nglobals [ g ]\n\nto setup\n  set g 1\nend\n\n\
                    to-report page [ u ]\n  report fetch:url u\nend\n\nto go tick end\n";
    let (out, names) = disable(code, fetch);
    assert_eq!(names, ["the extensions entry", "page"]);
    assert!(out.contains("\nextensions [ csv ]\n"), "{out}");
    assert!(out.contains("; extensions [ csv fetch ]\n"), "{out}");
    assert!(
        out.contains("to-report page [ u ]\n  error \"page uses the fetch"),
        "{out}"
    );
    assert!(out.contains("to setup\n  set g 1\nend\n"), "{out}");
    assert!(out.contains("to go tick end\n"), "{out}");
    assert!(
        !out.lines()
            .any(|l| !l.starts_with(';') && l.contains("fetch:"))
    );
    let (back, found) = logos_project::carry::restore_disabled(&out);
    assert_eq!(back, code);
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|d| d.restored && d.feature == "fetch"));
    // Nothing to disable in a model without it.
    assert_eq!(disable("to go\nend\n", fetch).0, "to go\nend\n");
}
