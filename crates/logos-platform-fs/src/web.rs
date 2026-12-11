//! In a web page: the table of the files the page was exported with.

use std::io;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use crate::table::Table;

fn files() -> &'static Mutex<Table> {
    static FILES: OnceLock<Mutex<Table>> = OnceLock::new();
    FILES.get_or_init(|| Mutex::new(Table::default()))
}

/// Sets the files a page carries, for the model opened next (they replace any before).
pub fn install(table: Table) {
    *files().lock().unwrap() = table;
}

fn not_found(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        format!(
            "{} is not included in this web page (a page carries only the files its model had beside it when it was exported)",
            path.display()
        ),
    )
}

/// `std::fs::read`, from the page's files.
pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let path = path.as_ref();
    files()
        .lock()
        .unwrap()
        .get(path)
        .map(<[u8]>::to_vec)
        .ok_or_else(|| not_found(path))
}

/// `std::fs::read_to_string`, from the page's files.
pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    let bytes = read(path)?;
    String::from_utf8(bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "stream did not contain valid UTF-8",
        )
    })
}

/// `Path::exists`: a file or a folder the page carries.
pub fn exists(path: impl AsRef<Path>) -> bool {
    let t = files().lock().unwrap();
    t.get(path.as_ref()).is_some() || t.is_dir(path.as_ref())
}

/// `Path::is_file`.
pub fn is_file(path: impl AsRef<Path>) -> bool {
    files().lock().unwrap().get(path.as_ref()).is_some()
}

/// `Path::is_dir`.
pub fn is_dir(path: impl AsRef<Path>) -> bool {
    files().lock().unwrap().is_dir(path.as_ref())
}
