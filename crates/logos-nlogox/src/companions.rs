//! The files that travel with a model beside it: its `data/` folder (the data files a person
//! added, the layers of a landscape, their dictionaries and notices), `logos.toml` and the
//! notices `ATTRIBUTION.md` and `PROVENANCE.md`. Every export and copy that makes a new folder
//! for a model uses this one list, so none of them leaves data behind.
//!
//! Left out: `data/private/` (data the person keeps to themselves) and `data/.removed/` (what
//! Logos moved aside when a layer was removed). A link is never followed: it is named in
//! [`Companions::skipped`] so the export can say so.

use std::path::Path;

/// The loose files beside the model that travel with it.
pub const FILES: [&str; 3] = ["logos.toml", "ATTRIBUTION.md", "PROVENANCE.md"];

/// What travels with the model in `dir`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Companions {
    /// Paths relative to the model's folder, with `/`, in name order.
    pub files: Vec<String>,
    /// Links that were not followed, relative to the model's folder.
    pub skipped: Vec<String>,
}

impl Companions {
    /// The files under `data/`.
    pub fn data_count(&self) -> usize {
        self.files.iter().filter(|f| f.starts_with("data/")).count()
    }
}

/// The files that travel with the model whose folder is `dir`.
pub fn of(dir: &Path) -> Companions {
    let mut out = Companions::default();
    for name in FILES {
        let path = dir.join(name);
        match std::fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_symlink() => out.skipped.push(name.to_owned()),
            Ok(m) if m.is_file() => out.files.push(name.to_owned()),
            _ => {}
        }
    }
    walk(&dir.join("data"), "data", &mut out);
    out.files.sort();
    out
}

fn walk(dir: &Path, rel: &str, out: &mut Companions) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if rel == "data" && matches!(name.as_str(), "private" | ".removed") {
            continue;
        }
        let path = format!("{rel}/{name}");
        let Ok(t) = e.file_type() else { continue };
        if t.is_symlink() {
            out.skipped.push(path);
        } else if t.is_dir() {
            walk(&e.path(), &path, out);
        } else {
            out.files.push(path);
        }
    }
}

/// Copies the files of [`of`]`(from)` into `to` (made as needed), by bytes. A file that is
/// already there with other content is not overwritten: it is named in the second list. Does
/// nothing when both are the same folder. Returns the files copied and the files left alone.
pub fn copy(from: &Path, to: &Path) -> Result<(Vec<String>, Vec<String>), String> {
    let same = std::fs::canonicalize(from).ok() == std::fs::canonicalize(to).ok()
        && std::fs::canonicalize(from).is_ok();
    if same {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut copied = Vec::new();
    let mut kept = Vec::new();
    for rel in of(from).files {
        let src = from.join(&rel);
        let dst = to.join(&rel);
        if dst.exists() {
            let same_bytes = std::fs::read(&src).ok() == std::fs::read(&dst).ok();
            if !same_bytes {
                kept.push(rel);
            }
            continue;
        }
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::copy(&src, &dst).map_err(|e| format!("{rel}: {e}"))?;
        copied.push(rel);
    }
    Ok((copied, kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(root: &Path) {
        for (p, t) in [
            ("logos.toml", "[landscape]\n"),
            ("ATTRIBUTION.md", "notice"),
            ("data/relief/relief.asc", "ncols 1"),
            ("data/relief/relief.dictionary.toml", "[source]\n"),
            ("data/private/secret.csv", "x"),
            ("data/.removed/old.csv", "x"),
        ] {
            let f = root.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, t).unwrap();
        }
    }

    #[test]
    fn lists_data_and_notices_but_not_private_or_removed() {
        let d = tempdir("list");
        fixture(&d);
        let c = of(&d);
        assert_eq!(
            c.files,
            [
                "ATTRIBUTION.md",
                "data/relief/relief.asc",
                "data/relief/relief.dictionary.toml",
                "logos.toml"
            ]
        );
        assert_eq!(c.data_count(), 2);
    }

    #[test]
    fn copy_carries_them_and_keeps_a_different_file() {
        let (a, b) = (tempdir("copy-a"), tempdir("copy-b"));
        fixture(&a);
        std::fs::write(b.join("ATTRIBUTION.md"), "mine").unwrap();
        let (copied, kept) = copy(&a, &b).unwrap();
        assert_eq!(kept, ["ATTRIBUTION.md"]);
        assert_eq!(copied.len(), 3);
        assert!(b.join("data/relief/relief.dictionary.toml").is_file());
        assert!(!b.join("data/private").exists());
        assert_eq!(
            std::fs::read_to_string(b.join("ATTRIBUTION.md")).unwrap(),
            "mine"
        );
    }

    fn tempdir(name: &str) -> std::path::PathBuf {
        let d =
            std::env::temp_dir().join(format!("logos-companions-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}
