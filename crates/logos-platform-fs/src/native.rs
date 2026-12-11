//! On a computer: `std::fs`.

use std::path::Path;

pub use std::fs::{read, read_to_string};

use crate::table::Table;

/// `Path::exists`.
#[inline]
pub fn exists(path: impl AsRef<Path>) -> bool {
    path.as_ref().exists()
}

/// `Path::is_file`.
#[inline]
pub fn is_file(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_file()
}

/// `Path::is_dir`.
#[inline]
pub fn is_dir(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_dir()
}

/// A web page's files: nothing to do on a computer, where the files are the computer's.
#[inline]
pub fn install(_files: Table) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(path: &Path) {
        assert_eq!(exists(path), path.exists(), "exists {}", path.display());
        assert_eq!(is_file(path), path.is_file(), "is_file {}", path.display());
        assert_eq!(is_dir(path), path.is_dir(), "is_dir {}", path.display());
    }

    #[test]
    fn the_helpers_are_the_paths_own_methods() {
        let dir = std::env::temp_dir().join(format!("logos-platform-fs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.txt");
        std::fs::write(&file, "x").unwrap();
        same(&file);
        same(&dir);
        same(&dir.join("missing"));
        same(Path::new(""));
        same(&file.join("below-a-file"));
        assert_eq!(read(&file).unwrap(), b"x");
        assert_eq!(read_to_string(&file).unwrap(), "x");
        #[cfg(unix)]
        {
            let broken = dir.join("broken");
            std::os::unix::fs::symlink(dir.join("nowhere"), &broken).unwrap();
            same(&broken);
            assert!(!exists(&broken), "a broken link does not exist");
            let to_file = dir.join("to-file");
            std::os::unix::fs::symlink(&file, &to_file).unwrap();
            same(&to_file);
            let to_dir = dir.join("to-dir");
            std::os::unix::fs::symlink(&dir, &to_dir).unwrap();
            same(&to_dir);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
