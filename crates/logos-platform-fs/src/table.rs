//! The files a web page carries: a table from a path, under [`crate::ROOT`], to the bytes.

use std::collections::BTreeMap;
use std::path::Path;

/// The files of a page, by path relative to the model's folder (`data/a.csv`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Table {
    files: BTreeMap<String, Vec<u8>>,
}

/// A path as the table keys it: `/` for `\`, no `.` or empty parts, `..` taken lexically, and
/// relative to the model's folder: a path under [`crate::ROOT`] has that part taken off, a
/// path that is relative is relative to the folder already, and any other absolute path
/// (`None`) is not the page's.
pub fn key(path: &Path) -> Option<String> {
    let s = path.to_string_lossy().replace('\\', "/");
    let absolute = s.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in s.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    if absolute {
        let root: Vec<&str> = crate::ROOT.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() < root.len() || parts[..root.len()] != root[..] {
            return None;
        }
        parts.drain(..root.len());
    }
    Some(parts.join("/"))
}

impl Table {
    /// Adds a file by its path relative to the model's folder.
    pub fn insert(&mut self, path: &str, bytes: Vec<u8>) {
        if let Some(k) = key(Path::new(path)) {
            self.files.insert(k, bytes);
        }
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// A file's bytes.
    pub fn get(&self, path: &Path) -> Option<&[u8]> {
        let k = key(path)?;
        self.files.get(&k).map(Vec::as_slice)
    }

    /// Whether `path` is a folder with a file somewhere below it (the model's folder is one).
    pub fn is_dir(&self, path: &Path) -> bool {
        let Some(k) = key(path) else { return false };
        if k.is_empty() {
            return true;
        }
        let below = format!("{k}/");
        self.files
            .range(below.clone()..)
            .next()
            .is_some_and(|(f, _)| f.starts_with(&below))
    }

    /// The names directly in the folder `path`: files, and folders (with a `/` after), sorted.
    pub fn list(&self, path: &Path) -> Option<Vec<String>> {
        if !self.is_dir(path) {
            return None;
        }
        let k = key(path)?;
        let prefix = if k.is_empty() {
            String::new()
        } else {
            format!("{k}/")
        };
        let mut out: Vec<String> = Vec::new();
        for f in self.files.keys().filter(|f| f.starts_with(&prefix)) {
            let rest = &f[prefix.len()..];
            let name = match rest.split_once('/') {
                Some((dir, _)) => format!("{dir}/"),
                None => rest.to_owned(),
            };
            if out.last() != Some(&name) {
                out.push(name);
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        let mut t = Table::default();
        t.insert("data/a.csv", b"1,2".to_vec());
        t.insert("data/sub/b.csv", b"3".to_vec());
        t.insert("logos.toml", b"[x]".to_vec());
        t
    }

    #[test]
    fn a_file_is_found_by_its_path_in_any_spelling() {
        let t = table();
        for p in [
            "data/a.csv",
            "/model/data/a.csv",
            "./data/a.csv",
            "data//a.csv",
            "data\\a.csv",
            "/model/data/sub/../a.csv",
            "other/../data/a.csv",
        ] {
            assert_eq!(t.get(Path::new(p)), Some(&b"1,2"[..]), "{p}");
        }
        assert_eq!(t.get(Path::new("/elsewhere/data/a.csv")), None);
        assert_eq!(t.get(Path::new("data/missing.csv")), None);
        assert_eq!(t.get(Path::new("../data/a.csv")), None);
        assert_eq!(t.get(Path::new("data")), None, "a folder is not a file");
    }

    #[test]
    fn folders_are_known_by_what_is_below_them() {
        let t = table();
        assert!(t.is_dir(Path::new("data")));
        assert!(t.is_dir(Path::new("/model/data/sub")));
        assert!(t.is_dir(Path::new("/model")));
        assert!(t.is_dir(Path::new("")));
        assert!(!t.is_dir(Path::new("data/a.csv")));
        assert!(
            !t.is_dir(Path::new("dat")),
            "a prefix of a name is not a folder"
        );
        assert_eq!(
            t.list(Path::new("data")).unwrap(),
            vec!["a.csv".to_owned(), "sub/".to_owned()]
        );
        assert_eq!(
            t.list(Path::new("/model")).unwrap(),
            vec!["data/".to_owned(), "logos.toml".to_owned()]
        );
        assert_eq!(t.list(Path::new("nowhere")), None);
    }
}
