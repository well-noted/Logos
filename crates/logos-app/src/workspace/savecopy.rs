//! Save As to another folder: the files that travel with a model (its `data/` folder,
//! `logos.toml`, `ATTRIBUTION.md`, `PROVENANCE.md`; see `logos_nlogox::companions`) follow it.

use std::path::Path;

/// Copies the model's companions from the old model's folder to the new one's. When the new
/// folder is the old one nothing happens. A file already in the new folder with other content
/// is never overwritten; the result names it (and any other trouble) in plain words.
pub fn follow_save_as(old: &Path, new: &Path) -> Vec<String> {
    let (Some(from), Some(to)) = (old.parent(), new.parent()) else {
        return Vec::new();
    };
    let (copied, kept) = match logos_nlogox::companions::copy(from, to) {
        Ok(r) => r,
        Err(e) => {
            return vec![format!(
                "The model's data wasn't copied beside the new model: {e}"
            )];
        }
    };
    let mut problems: Vec<String> = kept
        .into_iter()
        .map(|f| {
            format!("{f} is already beside the new model with other content, so it wasn't copied")
        })
        .collect();
    // A project file that names the old model now names the new one.
    if copied.iter().any(|f| f == "logos.toml") {
        let path = to.join("logos.toml");
        let old_name = old.file_name().map(|n| n.to_string_lossy().into_owned());
        let new_name = new.file_name().map(|n| n.to_string_lossy().into_owned());
        if let (Some(old_name), Some(new_name), Ok(text)) =
            (old_name, new_name, std::fs::read_to_string(&path))
            && let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>()
            && doc
                .get("project")
                .and_then(|p| p.get("model"))
                .and_then(|m| m.as_str())
                == Some(old_name.as_str())
        {
            doc["project"]["model"] = toml_edit::value(new_name);
            if let Err(e) = std::fs::write(&path, doc.to_string()) {
                problems.push(format!(
                    "logos.toml names the old model and couldn't be updated: {e}"
                ));
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_and_project_files_follow_the_model_to_another_folder() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(a.path().join("data/relief")).unwrap();
        std::fs::write(a.path().join("data/relief/relief.asc"), "ncols 1").unwrap();
        std::fs::write(
            a.path().join("data/relief/relief.dictionary.toml"),
            "[source]\n",
        )
        .unwrap();
        std::fs::write(
            a.path().join("logos.toml"),
            "[project]\nmodel = \"old.nlogox\"\n",
        )
        .unwrap();
        let problems = follow_save_as(&a.path().join("old.nlogox"), &b.path().join("new.nlogox"));
        assert!(problems.is_empty(), "{problems:?}");
        assert!(b.path().join("data/relief/relief.asc").is_file());
        assert!(
            b.path()
                .join("data/relief/relief.dictionary.toml")
                .is_file()
        );
        let toml = std::fs::read_to_string(b.path().join("logos.toml")).unwrap();
        assert!(toml.contains("model = \"new.nlogox\""), "{toml}");
        // The old folder is left as it was.
        assert!(
            std::fs::read_to_string(a.path().join("logos.toml"))
                .unwrap()
                .contains("old.nlogox")
        );
    }

    #[test]
    fn the_same_folder_is_left_alone_and_a_different_file_is_never_overwritten() {
        let a = tempfile::tempdir().unwrap();
        std::fs::write(a.path().join("logos.toml"), "x = 1\n").unwrap();
        assert!(follow_save_as(&a.path().join("a.nlogox"), &a.path().join("b.nlogox")).is_empty());
        let b = tempfile::tempdir().unwrap();
        std::fs::write(b.path().join("logos.toml"), "mine = 1\n").unwrap();
        let problems = follow_save_as(&a.path().join("a.nlogox"), &b.path().join("b.nlogox"));
        assert_eq!(problems.len(), 1);
        assert_eq!(
            std::fs::read_to_string(b.path().join("logos.toml")).unwrap(),
            "mine = 1\n"
        );
    }
}
