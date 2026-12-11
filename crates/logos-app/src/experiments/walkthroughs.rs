//! Walkthrough files (`*.lgw`): guided tours written as small text files, read and run by
//! the front end (`app/src/tours.ts`). The host only reads them: one the user opens, and the one
//! a Logos assignment carries among its files, offered to the student when its model opens.
//! Also the recent models that are assignments', for a student's start page.

use std::path::Path;

use logos_experiment::assignment::Manifest;

use crate::session::{AppError, AppResult};

/// Larger than any walkthrough needs; a file over it isn't one.
pub const MAX_BYTES: u64 = 256 * 1024;

fn is_walkthrough(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".lgw")
}

/// The text of the walkthrough file at `path`.
pub fn read(path: &Path) -> AppResult<String> {
    let name = path.to_string_lossy();
    if !is_walkthrough(&name) {
        return Err(AppError::new(format!(
            "{name} isn't a walkthrough (*.lgw)."
        )));
    }
    let size = std::fs::metadata(path)
        .map_err(|e| AppError::new(format!("Can't read {name}: {e}")))?
        .len();
    if size > MAX_BYTES {
        return Err(AppError::new(format!(
            "{name} is {} KB, larger than a walkthrough can be ({} KB).",
            size / 1024,
            MAX_BYTES / 1024
        )));
    }
    std::fs::read_to_string(path).map_err(|e| AppError::new(format!("Can't read {name}: {e}")))
}

/// Larger than any walkthrough's picture or short video needs.
pub const MAX_MEDIA_BYTES: u64 = 8 * 1024 * 1024;

/// The kinds of picture a walkthrough's `image:` line may name, by extension, with their type.
const MEDIA: &[(&str, &str)] = &[
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webm", "video/webm"),
];

/// A picture beside the walkthrough file `tour`, named by its `image:` line (`src`, a path
/// relative to the walkthrough's folder that stays inside it), as a data URL the card can show.
/// The card shows it as an image or a muted video, never as a page, so an SVG's scripts don't run.
pub fn media(tour: &Path, src: &str) -> AppResult<String> {
    use base64::Engine as _;
    let rel = Path::new(src);
    let inside = !src.is_empty()
        && rel
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
    if !inside {
        return Err(AppError::new(format!(
            "{src} isn't a picture beside the walkthrough."
        )));
    }
    let ext = rel
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let Some((_, mime)) = MEDIA.iter().find(|(e, _)| *e == ext) else {
        return Err(AppError::new(format!(
            "{src} isn't a picture a walkthrough can show (.svg, .png, .jpg, .gif or .webm)."
        )));
    };
    let Some(folder) = tour.parent() else {
        return Err(AppError::new(format!(
            "{src}: the walkthrough has no folder."
        )));
    };
    let path = folder.join(rel);
    let size = std::fs::metadata(&path)
        .map_err(|e| AppError::new(format!("Can't read {src}: {e}")))?
        .len();
    if size > MAX_MEDIA_BYTES {
        return Err(AppError::new(format!(
            "{src} is {} MB, larger than a walkthrough's picture can be ({} MB).",
            size / (1024 * 1024),
            MAX_MEDIA_BYTES / (1024 * 1024)
        )));
    }
    let bytes =
        std::fs::read(&path).map_err(|e| AppError::new(format!("Can't read {src}: {e}")))?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Larger than any completion record needs.
pub const MAX_RECORD_BYTES: usize = 1024 * 1024;

/// Writes a walkthrough's completion record (plain text, for an instructor) to `path`, a file the
/// user chose in the save dialog.
pub fn write_record(path: &Path, text: &str) -> AppResult<()> {
    let name = path.to_string_lossy();
    if !name.to_ascii_lowercase().ends_with(".txt") {
        return Err(AppError::new(format!(
            "{name}: a completion record is a text file (*.txt)."
        )));
    }
    if text.len() > MAX_RECORD_BYTES {
        return Err(AppError::new("The completion record is too large to save."));
    }
    std::fs::write(path, text).map_err(|e| AppError::new(format!("Can't save {name}: {e}")))
}

/// The largest starter model a walkthrough may copy out: a model is a few hundred KB at most.
pub const MAX_STARTER_BYTES: usize = 4 * 1024 * 1024;

/// Copies a bundled starter model (Learn ABM) to `path`, in the learner's own folder, unless a file
/// is there already: the learner's work on it is never overwritten. Says whether it wrote one.
pub fn write_starter(path: &Path, text: &str) -> AppResult<bool> {
    let name = path.to_string_lossy();
    if !name.to_ascii_lowercase().ends_with(".nlogox") {
        return Err(AppError::new(format!(
            "{name}: a starter model is a NetLogo model (*.nlogox)."
        )));
    }
    if text.len() > MAX_STARTER_BYTES {
        return Err(AppError::new("The starter model is too large to copy."));
    }
    if path.exists() {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| AppError::new(format!("Can't make the folder {}: {e}", dir.display())))?;
    }
    std::fs::write(path, text).map_err(|e| AppError::new(format!("Can't save {name}: {e}")))?;
    Ok(true)
}

/// A walkthrough an assignment carries: its file name in the package, and its text.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Carried {
    pub name: String,
    pub text: String,
}

/// The walkthroughs the assignment beside `model` lists among its files, in its order; none for
/// a model that isn't an assignment's, or files that are missing or unreadable.
pub fn of_assignment(model: &Path) -> Vec<Carried> {
    let Some(m) = Manifest::beside(model) else {
        return Vec::new();
    };
    let Some(folder) = model.parent() else {
        return Vec::new();
    };
    m.files
        .iter()
        .filter(|f| is_walkthrough(f))
        // The manifest's names are checked when the package is opened; this keeps to the folder.
        .filter(|f| {
            Path::new(f.as_str())
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        })
        .filter_map(|f| {
            read(&folder.join(f)).ok().map(|text| Carried {
                name: f.clone(),
                text,
            })
        })
        .collect()
}

/// A recent model that is an assignment's: its path and the assignment's title.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RecentAssignment {
    pub path: String,
    pub title: String,
}

/// Those of `recent` (model paths) that an assignment unpacked, in order: a student's start page
/// lists them as their assignments.
pub fn recent_assignments(recent: &[String]) -> Vec<RecentAssignment> {
    recent
        .iter()
        .filter_map(|p| {
            Manifest::beside(Path::new(p)).map(|m| RecentAssignment {
                path: p.clone(),
                title: m.title,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOUR: &str = "---\ntitle: Part A\n---\n\n## Look\nText.\n";

    fn assignment(dir: &Path, files: &[&str]) -> std::path::PathBuf {
        let model = dir.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        let m = Manifest {
            title: "A".into(),
            model: "m.nlogox".into(),
            files: files.iter().map(|s| s.to_string()).collect(),
            ..Manifest::default()
        };
        std::fs::write(dir.join("assignment.toml"), m.to_toml()).unwrap();
        model
    }

    #[test]
    fn reads_only_walkthrough_files_of_a_sensible_size() {
        let dir = tempfile::tempdir().unwrap();
        let ok = dir.path().join("a.lgw");
        std::fs::write(&ok, TOUR).unwrap();
        assert_eq!(read(&ok).unwrap(), TOUR);
        let other = dir.path().join("a.txt");
        std::fs::write(&other, TOUR).unwrap();
        assert!(read(&other).is_err());
        let big = dir.path().join("big.lgw");
        std::fs::write(&big, vec![b'a'; MAX_BYTES as usize + 1]).unwrap();
        assert!(read(&big).unwrap_err().message.contains("larger"));
    }

    #[test]
    fn reads_only_pictures_beside_the_walkthrough() {
        let dir = tempfile::tempdir().unwrap();
        let tour = dir.path().join("t.lgw");
        std::fs::write(&tour, TOUR).unwrap();
        std::fs::create_dir(dir.path().join("media")).unwrap();
        std::fs::write(dir.path().join("media").join("a.svg"), "<svg/>").unwrap();
        std::fs::write(dir.path().join("b.png"), [137u8, 80, 78, 71]).unwrap();
        std::fs::write(dir.path().join("c.html"), "<p>").unwrap();
        assert_eq!(
            media(&tour, "media/a.svg").unwrap(),
            "data:image/svg+xml;base64,PHN2Zy8+"
        );
        assert_eq!(
            media(&tour, "b.png").unwrap(),
            "data:image/png;base64,iVBORw=="
        );
        for bad in ["c.html", "../b.png", "", "missing.png"] {
            assert!(media(&tour, bad).is_err(), "{bad}");
        }
        let abs = dir.path().join("b.png").to_string_lossy().into_owned();
        assert!(media(&tour, &abs).is_err(), "an absolute path");
    }

    #[test]
    fn copies_a_starter_once_and_never_over_the_learners_work() {
        let dir = std::env::temp_dir().join(format!("logos-starter-{}", std::process::id()));
        let file = dir.join("Learn ABM").join("Unit 1").join("pigs.nlogox");
        assert!(write_starter(&file, "<model>one</model>").unwrap());
        std::fs::write(&file, "<model>the learner's work</model>").unwrap();
        assert!(!write_starter(&file, "<model>one</model>").unwrap());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "<model>the learner's work</model>"
        );
        assert!(write_starter(&dir.join("x.txt"), "no").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn writes_a_completion_record_as_text() {
        let dir = tempfile::tempdir().unwrap();
        let ok = dir.path().join("record.txt");
        write_record(&ok, "Walkthrough: A\n").unwrap();
        assert_eq!(std::fs::read_to_string(&ok).unwrap(), "Walkthrough: A\n");
        assert!(write_record(&dir.path().join("record.exe"), "x").is_err());
        assert!(write_record(&ok, &"a".repeat(MAX_RECORD_BYTES + 1)).is_err());
    }

    #[test]
    fn finds_the_walkthroughs_an_assignment_lists() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("tour.lgw"), TOUR).unwrap();
        std::fs::write(dir.path().join("stray.lgw"), TOUR).unwrap();
        std::fs::write(dir.path().join("data.csv"), "1,2").unwrap();
        let model = assignment(
            dir.path(),
            &["data.csv", "tour.lgw", "missing.lgw", "../up.lgw"],
        );
        let found = of_assignment(&model);
        assert_eq!(
            found,
            vec![Carried {
                name: "tour.lgw".into(),
                text: TOUR.into()
            }]
        );
        let recent = [
            model.to_string_lossy().into_owned(),
            "/nowhere/m.nlogox".to_owned(),
        ];
        assert_eq!(
            recent_assignments(&recent),
            vec![RecentAssignment {
                path: recent[0].clone(),
                title: "A".into()
            }]
        );
        // A model that isn't an assignment's carries none, whatever lies beside it.
        std::fs::remove_file(dir.path().join("assignment.toml")).unwrap();
        assert!(of_assignment(&model).is_empty());
        assert!(recent_assignments(&recent).is_empty());
    }
}
