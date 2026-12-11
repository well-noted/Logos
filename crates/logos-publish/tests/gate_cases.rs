//! The gate cases of `publish/tests/fixtures/gates/*`: one folder, one verdict, in Rust and in Python (`publish/tests/test_gate_cases.py`
//! maps `protected_data_problems` to the same rule names). Each folder is an invented model folder with an `expected.json`
//! (`{"refusals": [...]}`, sorted, repeats kept) and, for links, a `symlinks.json` (`{"links": {path: target}}`) the test makes.
//! `publish/tests/skip-list.json` holds the folder walk's skip list, pinned here and in Python to the same literals.
//!
//! A tree that has `publish/public-tree.toml` must have its fixtures, so a missing one fails; the public copy has no `publish/`
//! and skips.

use std::path::{Path, PathBuf};

use logos_publish::protected::{
    CORPUS_ENTRY_KEYS, CORPUS_EXEMPTIONS_FILE, CORPUS_NOT_DATA_EXTENSIONS, MAX_LINK_ENTRIES,
    MAX_PACKAGE_ENTRIES, MAX_TREE_DEPTH, OWN_LEDGER, OWN_LEDGER_DIR, OWN_OUTPUT_FOLDERS,
    PACKAGE_MARKERS, PACKAGE_PROJECT_FILES, PACKAGE_README_MARK, ProtectedInputs,
    TREE_SKIPPED_NAMES, corpus_findings, corpus_findings_in, corpus_glob, parse_corpus_exemptions,
};

const SIDE_FILES: [&str; 3] = ["expected.json", "export.json", "symlinks.json"];

fn publish_tests() -> Option<PathBuf> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = repo.join("publish/tests");
    if dir.is_dir() {
        Some(dir)
    } else if repo.join("publish/public-tree.toml").is_file() {
        panic!("missing publish/tests in a tree that has publish/public-tree.toml")
    } else {
        eprintln!("skipped: no publish/tests in this tree (the public copy)");
        None
    }
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let name = e.file_name();
        let target = to.join(&name);
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &target);
        } else if !SIDE_FILES.iter().any(|s| name == *s) {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}

fn json(path: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The skip list is one list in Rust and Python: these constants equal the literals of `skip-list.json`.
#[test]
fn the_skip_list_is_pinned_to_the_shared_literals() {
    let Some(tests) = publish_tests() else { return };
    let doc = json(&tests.join("skip-list.json"));
    let strings = |k: &str| -> Vec<String> {
        doc[k]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(TREE_SKIPPED_NAMES.to_vec(), strings("tree_skipped_names"));
    assert_eq!(OWN_OUTPUT_FOLDERS.to_vec(), strings("own_output_folders"));
    assert_eq!(
        PACKAGE_README_MARK,
        doc["package_readme_mark"].as_str().unwrap()
    );
    assert_eq!(PACKAGE_MARKERS.to_vec(), strings("package_markers"));
    assert_eq!(OWN_LEDGER, doc["own_ledger"].as_str().unwrap());
    assert_eq!(OWN_LEDGER_DIR, doc["own_ledger_dir"].as_str().unwrap());
    assert_eq!(
        PACKAGE_PROJECT_FILES.to_vec(),
        strings("package_project_files")
    );
    assert_eq!(
        MAX_TREE_DEPTH as u64,
        doc["max_tree_depth"].as_u64().unwrap()
    );
    assert_eq!(
        MAX_LINK_ENTRIES as u64,
        doc["max_link_entries"].as_u64().unwrap()
    );
    assert_eq!(
        MAX_PACKAGE_ENTRIES as u64,
        doc["max_package_entries"].as_u64().unwrap()
    );
    // The corpus rule's literals.
    assert_eq!(
        CORPUS_EXEMPTIONS_FILE,
        doc["corpus_exemptions_file"].as_str().unwrap()
    );
    assert_eq!(
        CORPUS_NOT_DATA_EXTENSIONS.to_vec(),
        strings("corpus_not_data_extensions")
    );
    assert_eq!(CORPUS_ENTRY_KEYS.to_vec(), strings("corpus_entry_keys"));
}

#[test]
fn every_gate_case_gives_its_expected_rule_names() {
    let Some(tests) = publish_tests() else { return };
    let gates = tests.join("fixtures/gates");
    let mut cases: Vec<PathBuf> = std::fs::read_dir(&gates)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    cases.sort();
    assert!(cases.len() >= 40, "{} cases", cases.len());
    for case in cases {
        let name = case.file_name().unwrap().to_string_lossy().into_owned();
        let tmp = tempfile::tempdir().unwrap();
        let work = tmp.path().join(&name);
        copy_tree(&case, &work);
        let links = case.join("symlinks.json");
        if links.is_file() {
            #[cfg(unix)]
            for (link, target) in json(&links)["links"].as_object().unwrap() {
                let at = work.join(link);
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                std::os::unix::fs::symlink(target.as_str().unwrap(), at).unwrap();
            }
            #[cfg(not(unix))]
            continue;
        }
        let mut want: Vec<String> = json(&case.join("expected.json"))["refusals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        want.sort();
        let inputs = ProtectedInputs::of_model_folder(&work);
        let mut got: Vec<String> = inputs
            .refusals()
            .iter()
            .map(|r| r.name.to_owned())
            .collect();
        got.sort();
        assert_eq!(got, want, "case {name}");
        // `needs_g4` (optional): whether the inputs need the Info rule's text.
        if let Some(g4) = json(&case.join("expected.json"))["needs_g4"].as_bool() {
            assert_eq!(inputs.needs_g4(), g4, "case {name}: needs_g4");
        }
    }
}

/// The corpus rule: the same cases as `publish/tests/test_corpus_rule.py`, from `corpus-cases.json`.
#[test]
fn the_corpus_rule_gives_the_shared_answers() {
    let Some(tests) = publish_tests() else { return };
    let doc = json(&tests.join("corpus-cases.json"));
    for g in doc["glob_cases"].as_array().unwrap() {
        let (p, f) = (g["pattern"].as_str().unwrap(), g["path"].as_str().unwrap());
        assert_eq!(
            corpus_glob(p, f),
            g["matches"].as_bool().unwrap(),
            "glob {p} on {f}"
        );
    }
    for c in doc["list_cases"].as_array().unwrap() {
        let r = parse_corpus_exemptions(c["text"].as_str().unwrap());
        assert_eq!(
            r.is_ok(),
            c["valid"].as_bool().unwrap(),
            "list case {}: {r:?}",
            c["name"]
        );
    }
    for c in doc["check_cases"].as_array().unwrap() {
        let files: Vec<String> = c["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        let list = c["list"].as_str();
        let got: Vec<(String, String)> = corpus_findings(list.ok_or("unreadable"), &files)
            .into_iter()
            .map(|r| (r.name.to_owned(), r.file))
            .collect();
        let want: Vec<(String, String)> = c["expect"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e[0].as_str().unwrap().to_owned(),
                    e[1].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(got, want, "check case {}", c["name"]);
    }
}

/// The files git tracks in this repository, or None where there is no git or no repository (a source archive).
fn tracked_files(repo: &Path) -> Option<Vec<String>> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["ls-files", "-z"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        String::from_utf8(out.stdout)
            .ok()?
            .split('\0')
            .filter(|f| !f.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// The shipped `corpus/` passes its own rule: every data file has a dictionary or an entry of the reviewed list.
#[test]
fn the_shipped_corpus_passes_the_corpus_rule() {
    let Some(_) = publish_tests() else { return };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Some(files) = tracked_files(&repo) else {
        eprintln!("skipped: no git repository here");
        return;
    };
    let found = corpus_findings_in(&repo, &files);
    assert!(
        found.is_empty(),
        "{} corpus finding(s): {:?}",
        found.len(),
        found
            .iter()
            .take(10)
            .map(|r| r.to_string())
            .collect::<Vec<_>>()
    );
}

/// A tree whose list is missing or is not UTF-8 refuses (the list is read from disk here, not given as text); a good one places the file.
#[test]
fn a_missing_or_unreadable_list_refuses() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("corpus")).unwrap();
    let files = vec!["corpus/a.csv".to_owned()];
    let found = corpus_findings_in(dir.path(), &files);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].file, CORPUS_EXEMPTIONS_FILE);
    assert_eq!(found[0].name, "corpus-exemptions-unreadable");
    std::fs::write(
        dir.path().join(CORPUS_EXEMPTIONS_FILE),
        b"version = 1\n# \xff\xfe\n",
    )
    .unwrap();
    let found = corpus_findings_in(dir.path(), &files);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "corpus-exemptions-unreadable");
    std::fs::write(
        dir.path().join(CORPUS_EXEMPTIONS_FILE),
        "version = 1\n[[exempt]]\npath = \"corpus/a.csv\"\nreviewer = \"R\"\ndate = \"2026-12-03\"\nreason = \"r\"\n",
    )
    .unwrap();
    assert!(corpus_findings_in(dir.path(), &files).is_empty());
    assert_eq!(
        corpus_findings_in(
            dir.path(),
            &["corpus/a.csv".to_owned(), "corpus/b.csv".to_owned()]
        )
        .len(),
        1
    );
}

/// A list that is a symbolic link refuses (unix: making a link needs no privilege there).
#[cfg(unix)]
#[test]
fn a_linked_list_refuses() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("corpus")).unwrap();
    std::fs::write(
        dir.path().join("real.toml"),
        "version = 1\n[[exempt]]\npath = \"corpus/a.csv\"\nreviewer = \"R\"\ndate = \"2026-12-03\"\nreason = \"r\"\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(
        dir.path().join("real.toml"),
        dir.path().join(CORPUS_EXEMPTIONS_FILE),
    )
    .unwrap();
    let found = corpus_findings_in(dir.path(), &["corpus/a.csv".to_owned()]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "corpus-exemptions-unreadable");
}
