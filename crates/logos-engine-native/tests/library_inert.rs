//! The shared-library recognizer (`logos_syntax::library`) is inert while the shipped registry
//! is empty: for every example model in the tree (each `.nlogox` code tab and each `.nls` file)
//! the text the engine compiles is the text the file holds, and nothing is reported. A registry
//! that names a library no model includes changes nothing either, and a model that includes no
//! registered library compiles and runs as it did.

mod common;

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use common::{blank, with_big_stack};
use logos_engine_native::Value;
use logos_syntax::library::{Registry, hash_text, view};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for e in read.flatten() {
        let p = e.path();
        if p.is_dir() {
            if e.file_name() != "node_modules" && e.file_name() != "target" {
                walk(&p, out);
            }
        } else if matches!(
            p.extension().and_then(|x| x.to_str()),
            Some("nlogox" | "nls")
        ) {
            out.push(p);
        }
    }
}

fn texts() -> Vec<(PathBuf, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for d in ["corpus", "app/dev", "crates/logos-engine-native/tests/data"] {
        walk(&root.join(d), &mut files);
    }
    files
        .into_iter()
        .filter_map(|p| {
            let raw = std::fs::read_to_string(&p).ok()?;
            let text = if p.extension().is_some_and(|x| x == "nlogox") {
                logos_nlogox::Nlogox::parse(raw).ok()?.code().ok()?
            } else {
                raw
            };
            Some((p, text))
        })
        .collect()
}

#[test]
fn the_shipped_registry_leaves_every_example_model_as_it_is() {
    let all = texts();
    assert!(all.len() > 20, "found only {} example texts", all.len());
    for (path, text) in &all {
        let v = view(&["", text], Registry::shipped());
        assert!(
            v.code.iter().all(|c| matches!(c, Cow::Borrowed(_))) && v.notes.is_empty(),
            "{}",
            path.display()
        );
    }
}

#[test]
fn a_registry_naming_another_library_changes_no_example_model() {
    let reg = Registry::parse(&format!(
        "[[library]]\nname = \"other\"\nversion = \"1\"\nsha256 = \"{}\"\n\
         [[library.procedure]]\nname = \"zz-not-in-any-model\"\nnative = \"zz\"\nconformance = \"r\"\n",
        hash_text("something else")
    ))
    .unwrap();
    for (path, text) in &texts() {
        let v = view(&["", text], &reg);
        assert!(
            v.code.iter().all(|c| matches!(c, Cow::Borrowed(_))) && v.notes.is_empty(),
            "{}",
            path.display()
        );
    }
}

#[test]
fn a_model_with_no_registered_library_compiles_and_runs_as_before() {
    with_big_stack(|| {
        let mut m = blank("globals [ result ]\nto setup\n  clear-all\n  set result 41 + 1\nend\n");
        m.run("setup").unwrap();
        assert_eq!(m.report("result").unwrap(), Value::Number(42.0));
        assert!(m.library_notes().is_empty());
    });
}
