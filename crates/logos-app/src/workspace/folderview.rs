//! The model's folder as the Files pane shows it: a read-only listing, one folder at a time
//! (folders open lazily), and a text file's first part for the read-only viewer.
//!
//! Nothing here writes. A path from the page is relative to the model's folder and may not leave
//! it: no `..`, no absolute path, and an entry that is a link to somewhere outside the folder is
//! left out of the listing (and refused when read).

use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::session::{AppError, AppResult};

/// The most entries listed for one folder (a folder of tens of thousands is not browsed here).
pub const MAX_ENTRIES: usize = 2000;
/// How many folders deep a path may go below the model's folder.
pub const MAX_DEPTH: usize = 12;
/// How much of a text file the viewer gets; the rest is left out with a note.
pub const MAX_TEXT: usize = 200 * 1024;
/// Folders never shown: tools' and version control's own.
const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "__pycache__",
    ".ipynb_checkpoints",
];
/// The extensions the read-only text view opens.
const TEXT_EXTENSIONS: &[&str] = &[
    "csv", "tsv", "toml", "md", "nls", "txt", "py", "json", "yaml", "yml", "nlogo", "nlogox",
    "lgw", "cfg", "ini", "log", "r", "rs", "html", "css", "js", "xml",
];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    pub name: String,
    /// Relative to the model's folder, with `/`.
    pub path: String,
    pub is_dir: bool,
    /// A file's size in bytes; 0 for a folder.
    pub size: u64,
    /// Milliseconds since 1970, when the file system says.
    pub modified_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FolderListing {
    /// The folder listed, relative to the model's folder ("" for the folder itself).
    pub path: String,
    /// Folders first, then files, each by name without regard to case.
    pub entries: Vec<FolderEntry>,
    /// More entries were there than [`MAX_ENTRIES`].
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TextView {
    pub text: String,
    pub size: u64,
    /// The file is longer than [`MAX_TEXT`]; `text` is its first part.
    pub truncated: bool,
}

/// Whether a name is left out of a listing: hidden (starts with a dot) or a tool's folder.
pub fn skipped(name: &str, is_dir: bool) -> bool {
    name.starts_with('.') || (is_dir && SKIP_DIRS.contains(&name))
}

/// Whether the text view opens a file of this name.
pub fn is_text(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| TEXT_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// A relative path from the page as a path under `root`: plain names only, at most
/// [`MAX_DEPTH`] deep, and (when it exists) really inside `root` after links are followed.
fn inside(root: &Path, rel: &str) -> AppResult<PathBuf> {
    let p = Path::new(rel);
    let mut depth = 0;
    for c in p.components() {
        match c {
            Component::Normal(n) => {
                depth += 1;
                if skipped(&n.to_string_lossy(), false) {
                    return Err(AppError::new(format!("{rel} isn't shown.")));
                }
            }
            Component::CurDir => {}
            _ => {
                return Err(AppError::new(format!(
                    "{rel} isn't a path inside the model's folder."
                )));
            }
        }
    }
    if depth > MAX_DEPTH {
        return Err(AppError::new(format!("{rel} is too deep to list.")));
    }
    let full = root.join(p);
    if let (Ok(real), Ok(base)) = (full.canonicalize(), root.canonicalize())
        && !real.starts_with(&base)
    {
        return Err(AppError::new(format!(
            "{rel} leads out of the model's folder."
        )));
    }
    Ok(full)
}

fn modified_ms(meta: &std::fs::Metadata) -> Option<u64> {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
}

/// The entries of `rel` (a folder under the model's folder; "" is the folder itself).
pub fn list(model: &Path, rel: &str) -> AppResult<FolderListing> {
    let root = model.parent().unwrap_or(Path::new("."));
    let dir = inside(root, rel)?;
    let base = root.canonicalize().ok();
    let reader = std::fs::read_dir(&dir)
        .map_err(|e| AppError::new(format!("Can't read the folder {rel}: {e}")))?;
    let rel_clean = rel.trim_matches('/').replace('\\', "/");
    let mut entries = Vec::new();
    let mut truncated = false;
    for item in reader.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        // Follow a link to see what it is, but leave out one that goes outside the folder.
        let Ok(meta) = std::fs::metadata(item.path()) else {
            continue;
        };
        if let (Some(base), Ok(real)) = (&base, item.path().canonicalize())
            && !real.starts_with(base)
        {
            continue;
        }
        let is_dir = meta.is_dir();
        if skipped(&name, is_dir) {
            continue;
        }
        if entries.len() >= MAX_ENTRIES {
            truncated = true;
            break;
        }
        entries.push(FolderEntry {
            path: if rel_clean.is_empty() {
                name.clone()
            } else {
                format!("{rel_clean}/{name}")
            },
            name,
            is_dir,
            size: if is_dir { 0 } else { meta.len() },
            modified_ms: modified_ms(&meta),
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(FolderListing {
        path: rel_clean,
        entries,
        truncated,
    })
}

/// The first part of a text file in the model's folder, for the read-only viewer.
pub fn read_text(model: &Path, rel: &str) -> AppResult<TextView> {
    use std::io::Read;
    let root = model.parent().unwrap_or(Path::new("."));
    let full = inside(root, rel)?;
    let name = full
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !is_text(&name) {
        return Err(AppError::new(format!(
            "{rel} isn't a text file Logos shows."
        )));
    }
    let file =
        std::fs::File::open(&full).map_err(|e| AppError::new(format!("Can't read {rel}: {e}")))?;
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut bytes = Vec::new();
    file.take(MAX_TEXT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| AppError::new(format!("Can't read {rel}: {e}")))?;
    let truncated = bytes.len() > MAX_TEXT;
    bytes.truncate(MAX_TEXT);
    // A cut may land inside a character: drop the broken end rather than show a replacement mark.
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) if truncated => {
            let good = e.utf8_error().valid_up_to();
            String::from_utf8_lossy(&e.into_bytes()[..good]).into_owned()
        }
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    };
    Ok(TextView {
        text,
        size,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("logos-folderview-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn names(l: &FolderListing) -> Vec<String> {
        l.entries.iter().map(|e| e.path.clone()).collect()
    }

    #[test]
    fn lists_one_folder_with_folders_first_and_skips_the_tools_and_hidden() {
        let d = temp("skip");
        let model = d.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        for dir in [
            "data",
            "Analysis",
            ".git",
            "target",
            "node_modules",
            "__pycache__",
            ".ipynb_checkpoints",
        ] {
            std::fs::create_dir_all(d.join(dir)).unwrap();
        }
        std::fs::write(d.join(".hidden"), "x").unwrap();
        std::fs::write(d.join("b.csv"), "a,b").unwrap();
        std::fs::write(d.join("A.md"), "# a").unwrap();
        std::fs::write(d.join("data/x.csv"), "1").unwrap();
        let top = list(&model, "").unwrap();
        assert_eq!(
            names(&top),
            ["Analysis", "data", "A.md", "b.csv", "m.nlogox"]
        );
        assert!(top.entries[0].is_dir && !top.entries[2].is_dir);
        assert_eq!(top.entries[3].size, 3);
        assert!(!top.truncated);
        let sub = list(&model, "data").unwrap();
        assert_eq!(names(&sub), ["data/x.csv"]);
        assert_eq!(sub.path, "data");
    }

    #[test]
    fn a_folder_of_too_many_entries_is_cut_and_says_so() {
        let d = temp("cap");
        let model = d.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        for i in 0..MAX_ENTRIES + 5 {
            std::fs::write(d.join(format!("f{i:05}.txt")), "").unwrap();
        }
        let l = list(&model, "").unwrap();
        assert_eq!(l.entries.len(), MAX_ENTRIES);
        assert!(l.truncated);
    }

    #[test]
    fn a_path_cannot_leave_the_models_folder_or_go_too_deep() {
        let d = temp("escape");
        let folder = d.join("model");
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        std::fs::write(d.join("outside.txt"), "secret").unwrap();
        let model = folder.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        for bad in ["..", "../model", "sub/../..", "/etc", "C:/Windows", ".git"] {
            assert!(list(&model, bad).is_err(), "{bad}");
        }
        assert!(read_text(&model, "../outside.txt").is_err());
        let deep = vec!["a"; MAX_DEPTH + 1].join("/");
        assert!(list(&model, &deep).is_err());
        assert!(list(&model, "sub").is_ok());
        assert!(list(&model, "./sub").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_folder_is_left_out_and_refused() {
        use std::os::unix::fs::symlink;
        let d = temp("link");
        let folder = d.join("model");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(d.join("elsewhere")).unwrap();
        std::fs::write(d.join("elsewhere/secret.txt"), "secret").unwrap();
        std::fs::write(d.join("outside.txt"), "secret").unwrap();
        let model = folder.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        std::fs::write(folder.join("inside.txt"), "ok").unwrap();
        symlink(d.join("elsewhere"), folder.join("out-dir")).unwrap();
        symlink(d.join("outside.txt"), folder.join("out-file.txt")).unwrap();
        symlink(folder.join("inside.txt"), folder.join("in-link.txt")).unwrap();
        let top = list(&model, "").unwrap();
        assert_eq!(names(&top), ["in-link.txt", "inside.txt", "m.nlogox"]);
        assert!(list(&model, "out-dir").is_err());
        assert!(read_text(&model, "out-file.txt").is_err());
        assert_eq!(read_text(&model, "in-link.txt").unwrap().text, "ok");
    }

    #[test]
    fn text_is_read_whole_when_short_and_cut_with_a_note_when_long() {
        let d = temp("text");
        let model = d.join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        std::fs::write(d.join("a.csv"), "x,y\n1,2\n").unwrap();
        let t = read_text(&model, "a.csv").unwrap();
        assert_eq!(t.text, "x,y\n1,2\n");
        assert!(!t.truncated);
        assert_eq!(t.size, 8);
        // Long, with a two-byte character straddling the cut.
        let mut long = "a".repeat(MAX_TEXT - 1);
        long.push('é');
        long.push_str("tail");
        std::fs::write(d.join("long.txt"), &long).unwrap();
        let t = read_text(&model, "long.txt").unwrap();
        assert!(t.truncated);
        assert_eq!(t.text, "a".repeat(MAX_TEXT - 1));
        assert_eq!(t.size, long.len() as u64);
        std::fs::write(d.join("p.png"), [0u8, 1, 2]).unwrap();
        assert!(read_text(&model, "p.png").is_err());
    }

    #[test]
    fn which_names_are_text() {
        for n in [
            "a.CSV", "b.toml", "c.md", "d.nls", "e.txt", "f.py", "g.json",
        ] {
            assert!(is_text(n), "{n}");
        }
        for n in ["a.png", "b.ipynb", "c", "d.mp4"] {
            assert!(!is_text(n), "{n}");
        }
    }
}
