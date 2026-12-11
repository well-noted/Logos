//! Every `.nlogox` file in the repository keeps each slider's and chooser's label equal to its
//! variable, because NetLogo 7.0.4 names such a widget by its label and a model with a different
//! label does not compile there (crates/logos-nlogox/src/labels.rs). A model we ship must open in
//! NetLogo, so a mismatch fails the build.
//!
//! The files are the ones git tracks (`git ls-files -z`), so build output and a user's scratch
//! copies are not scanned. Without git (a source archive) the test does nothing.

use std::path::{Path, PathBuf};
use std::process::Command;

use logos_nlogox::Nlogox;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

/// The tracked `.nlogox` files, or None when git can't list them here.
fn tracked() -> Option<Vec<PathBuf>> {
    let out = Command::new("git")
        .args(["ls-files", "-z", "--", "*.nlogox"])
        .current_dir(repo())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        out.stdout
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
            .map(|p| repo().join(String::from_utf8_lossy(p).as_ref()))
            .collect(),
    )
}

#[test]
fn every_nlogox_in_the_repo_labels_its_sliders_and_choosers_with_their_variables() {
    let Some(files) = tracked() else {
        eprintln!("git can't list the repository's files here; nothing scanned");
        return;
    };
    let mut bad = Vec::new();
    let mut read = 0;
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(model) = Nlogox::parse(text) else {
            continue;
        };
        read += 1;
        for m in model.label_mismatches() {
            bad.push(format!(
                "{}: {} {:?} is labeled {:?}",
                f.strip_prefix(repo()).unwrap_or(f).display(),
                m.element,
                m.variable,
                m.label
            ));
        }
    }
    eprintln!("scanned {read} of {} tracked .nlogox files", files.len());
    assert!(
        bad.is_empty(),
        "NetLogo 7.0.4 names a slider or chooser by its label, so these models won't compile in \
         NetLogo; set each label to its variable (the Interface tab's Repair labels does it):\n{}",
        bad.join("\n")
    );
}

#[test]
fn the_scan_finds_the_files_it_should() {
    // Guards the test above against passing because it listed nothing.
    if let Some(files) = tracked() {
        assert!(
            files.len() >= 3,
            "git listed only {} .nlogox files; is the pathspec right?",
            files.len()
        );
    }
}

/// Writes the repaired copy of each model in `LOGOS_REPAIR_IN` (a `;`-separated list of files) into
/// the folder `LOGOS_REPAIR_OUT`, for opening them in NetLogo's own application
/// (`runapp.sh`). Run by hand:
/// `LOGOS_REPAIR_IN=a.nlogox;b.nlogox LOGOS_REPAIR_OUT=out cargo test -p logos-nlogox --test labels_repo -- --ignored --nocapture`
#[test]
#[ignore = "writes files; run by hand"]
fn write_repaired_copies() {
    let (Ok(files), Ok(out)) = (
        std::env::var("LOGOS_REPAIR_IN"),
        std::env::var("LOGOS_REPAIR_OUT"),
    ) else {
        eprintln!("set LOGOS_REPAIR_IN and LOGOS_REPAIR_OUT");
        return;
    };
    std::fs::create_dir_all(&out).unwrap();
    for f in files.split(';').filter(|f| !f.is_empty()) {
        let mut model = Nlogox::parse(std::fs::read_to_string(f).unwrap()).unwrap();
        let done = model.repair_labels().unwrap();
        let name = Path::new(f).file_name().unwrap();
        std::fs::write(Path::new(&out).join(name), model.text()).unwrap();
        eprintln!("{f}: repaired {} labels", done.len());
        for r in done {
            eprintln!(
                "  {} {:?}: {:?} -> Logos label {:?}",
                r.element, r.variable, r.old_label, r.label
            );
        }
    }
}
