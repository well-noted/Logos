//! Readers for the files a user attaches to the assistant chat or grants it: one
//! layer for attachments and for `data.read`.
//!
//! Every file is untrusted input. Each read runs on a thread of its own with a time limit and
//! with panics caught, so a malformed file gives an error, never a crash or a hang; files over
//! the size limit are refused before they are opened; zip-based formats are read with a cap
//! on what they expand to. No reader opens a network connection, runs macros or scripts, or
//! loads anything the file links to.
//!
//! A parser can still end the process it runs in: a stack overflow or a failed allocation is
//! not a panic. The Logos binaries therefore read through
//! [`helper`], which runs these same readers in a process of its own.
//!
//! What the model receives for each kind is text ([`Content::text`]) and, for images, a
//! re-encoded image ([`Content::image`]). PDFs also keep their bytes so a provider that takes
//! PDFs natively can get the file itself.

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub mod derive;
mod document;
mod geo;
pub mod helper;
mod image;
mod pdf;
mod stats;
mod table;
mod text;

pub use table::{ColumnSummary, TableSummary};

/// What kind of file a name is, by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Plain text and text-like files: Markdown, JSON, XML, YAML, code, logs, SVG.
    Text,
    Pdf,
    /// CSV and TSV, Parquet, Feather and Arrow, and statistical-package files.
    Table,
    /// Excel and OpenDocument spreadsheets, sheet by sheet.
    Spreadsheet,
    /// Word, OpenDocument text and RTF.
    Document,
    Image,
    /// GeoJSON, shapefiles and ASCII grids, described, never sent whole.
    Geo,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Pdf => "pdf",
            Kind::Table => "table",
            Kind::Spreadsheet => "spreadsheet",
            Kind::Document => "document",
            Kind::Image => "image",
            Kind::Geo => "geo",
        }
    }
}

/// Why a read failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    /// Not a kind Logos reads; the message says what to do instead.
    Unsupported,
    /// Over a size limit.
    TooLarge,
    /// The file is damaged or not what its name says.
    Malformed,
    /// The read took longer than its time limit.
    TimedOut,
    /// The file could not be opened.
    Io,
    /// The reader's process ended without a result (a crash, running out of memory, output
    /// over the limit), or couldn't be started ([`helper`]).
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadError {
    pub kind: ErrorKind,
    pub message: String,
}

impl ReadError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> ReadError {
        ReadError {
            kind,
            message: message.into(),
        }
    }

    pub(crate) fn malformed(name: &str, why: impl std::fmt::Display) -> ReadError {
        ReadError::new(
            ErrorKind::Malformed,
            format!("{name} could not be read: {why}"),
        )
    }
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ReadError {}

/// Limits for one read.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    /// Larger files are refused before they are opened.
    pub file_bytes: u64,
    /// Text returned from one file; the rest is left out with a note.
    pub text_bytes: usize,
    /// Rows returned from a table or a sheet.
    pub rows: usize,
    /// Rows a summary reads (`data.describe`).
    pub describe_rows: usize,
    #[serde(with = "millis")]
    pub time: Duration,
    /// Images are scaled down to at most this many pixels on the long edge.
    pub image_edge: u32,
    /// Images are re-encoded until they are at most this many bytes.
    pub image_bytes: usize,
    /// What a zip-based file (Word, OpenDocument, Excel) may expand to.
    pub expanded_bytes: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            file_bytes: 25 << 20,
            text_bytes: 200_000,
            rows: 200,
            describe_rows: 100_000,
            time: Duration::from_secs(20),
            image_edge: 1568,
            image_bytes: 3_500_000,
            expanded_bytes: 200 << 20,
        }
    }
}

/// A time limit as whole milliseconds, for the helper's requests.
mod millis {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(d: &Duration, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u64(d.as_millis().min(u64::MAX as u128) as u64)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Duration, D::Error> {
        u64::deserialize(d).map(Duration::from_millis)
    }
}

/// Which part of a file to read. Fields that don't apply to a kind are ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Range {
    /// For text and documents: the first byte of the text to return.
    pub offset: Option<u64>,
    /// For text and documents: how many bytes of text to return (at most the limit).
    pub length: Option<u64>,
    /// For a PDF: pages, counted from 1.
    pub first_page: Option<u32>,
    pub last_page: Option<u32>,
    /// For a spreadsheet: the sheet by name; every sheet when left out.
    pub sheet: Option<String>,
    /// For a table or sheet: the first row returned, counted from 0, after the header.
    pub first_row: Option<usize>,
    /// For a table or sheet: how many rows (at most the limit).
    pub rows: Option<usize>,
}

/// An image as the model receives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageData {
    /// `image/png`, `image/jpeg`, `image/gif` or `image/webp`.
    pub mime: &'static str,
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub original_width: u32,
    pub original_height: u32,
}

/// A PDF's facts, for deciding whether to send it natively.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfInfo {
    pub pages: u32,
    /// Pages with no text layer (scans), counted from 1.
    pub pages_without_text: Vec<u32>,
}

/// What was read from a file.
#[derive(Debug, Clone)]
pub struct Content {
    pub kind: Kind,
    pub name: String,
    /// The file's size.
    pub bytes: u64,
    /// One line on what it is: "UTF-8 text", "PDF, 12 pages", "PNG 800 x 600".
    pub detail: String,
    /// What the model receives as text: the text itself, a table's schema and rows, a
    /// document's text, a PDF's text with page markers, a dataset's description. Empty for
    /// an image.
    pub text: String,
    pub image: Option<ImageData>,
    pub pdf: Option<PdfInfo>,
    /// What was not returned and how the file was read ("120 more rows not sent", "decoded
    /// as Windows-1252").
    pub notes: Vec<String>,
}

/// What a refused name gets: the reason and a suggestion.
fn unsupported(name: &str, ext: &str) -> ReadError {
    let suggestion = match ext {
        "doc" => "save it as .docx or PDF",
        "ppt" | "pptx" | "key" | "odp" => "export it as PDF",
        "pages" => "export it as .docx or PDF",
        "numbers" | "sav.gz" => "export it as CSV or .xlsx",
        "tif" | "tiff" => {
            "for a raster, export it as an ESRI ASCII grid (.asc); for a picture, as PNG"
        }
        "zip" | "gz" | "7z" | "rar" | "tar" => "unpack it and attach the files inside",
        "rds" | "rdata" | "rda" | "mat" | "h5" | "hdf5" | "nc" | "sqlite" | "db" => {
            "export the table as CSV or Parquet"
        }
        "heic" | "bmp" | "psd" | "ai" | "eps" => "export it as PNG or JPEG",
        _ => "export it as CSV, PDF or plain text",
    };
    let what = if ext.is_empty() {
        "a file with no extension".to_owned()
    } else {
        format!(".{ext} files")
    };
    ReadError::new(
        ErrorKind::Unsupported,
        format!("{name}: Logos doesn't read {what}; {suggestion}."),
    )
}

/// The extension of a name, lower case, without the dot.
pub(crate) fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// The kind of a file by its name, or why it is refused.
pub fn kind_of(name: &str) -> Result<Kind, ReadError> {
    let ext = extension(name);
    let base = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(name)
        .to_ascii_lowercase();
    if text::TEXT_NAMES.contains(&base.as_str()) {
        return Ok(Kind::Text);
    }
    Ok(match ext.as_str() {
        "pdf" => Kind::Pdf,
        "csv" | "tsv" | "tab" | "parquet" | "feather" | "arrow" | "arrows" | "ipc" | "sav"
        | "zsav" | "dta" | "sas7bdat" | "xpt" => Kind::Table,
        "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" => Kind::Spreadsheet,
        "docx" | "odt" | "rtf" => Kind::Document,
        "png" | "jpg" | "jpeg" | "gif" | "webp" => Kind::Image,
        "geojson" | "shp" | "asc" | "grd" => Kind::Geo,
        e if text::TEXT_EXTENSIONS.contains(&e) => Kind::Text,
        e => return Err(unsupported(name, e)),
    })
}

/// Runs `f` on a thread of its own, with panics caught and a time limit. A read that runs
/// over the limit is left to finish on its thread and its result dropped.
pub(crate) fn guarded<T: Send + 'static>(
    name: &str,
    time: Duration,
    f: impl FnOnce() -> Result<T, ReadError> + Send + 'static,
) -> Result<T, ReadError> {
    let (tx, rx) = mpsc::channel();
    let who = name.to_owned();
    let spawned = std::thread::Builder::new()
        .name("logos-reader".into())
        // Some parsers recurse on nested content. A stack overflow can't be caught (it ends
        // the process), so the stack is large enough for any nesting a real file has.
        .stack_size(64 << 20)
        .spawn(move || {
            let r = std::panic::catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
                Err(ReadError::malformed(
                    &who,
                    "the reader stopped on malformed content",
                ))
            });
            let _ = tx.send(r);
        });
    if let Err(e) = spawned {
        return Err(ReadError::new(ErrorKind::Io, e.to_string()));
    }
    match rx.recv_timeout(time) {
        Ok(r) => r,
        Err(_) => Err(ReadError::new(
            ErrorKind::TimedOut,
            format!(
                "{name} took longer than {} seconds to read and was left out",
                time.as_secs()
            ),
        )),
    }
}

fn too_large(name: &str, bytes: u64, limit: u64) -> ReadError {
    ReadError::new(
        ErrorKind::TooLarge,
        format!(
            "{name} is {}, over the {} limit for one file",
            size_text(bytes),
            size_text(limit)
        ),
    )
}

/// A size for people: "512 bytes", "3.4 KB", "25 MB".
pub fn size_text(bytes: u64) -> String {
    const K: f64 = 1024.0;
    let b = bytes as f64;
    if b < K {
        format!("{bytes} bytes")
    } else if b < K * K {
        format!("{:.1} KB", b / K)
    } else {
        format!("{:.1} MB", b / K / K)
    }
}

/// Whether a file of this name is read by Python ([`Env::python`]): SPSS, Stata and SAS files.
pub fn needs_python(name: &str) -> bool {
    stats::is_stats(name)
}

/// Options that come from the project rather than the file.
#[derive(Debug, Clone, Default)]
pub struct Env {
    /// A Python interpreter with pandas, for statistical-package files; `None` refuses them.
    pub python: Option<String>,
}

/// Reads a file on disk.
pub fn read_path(
    path: &Path,
    range: &Range,
    limits: &Limits,
    env: &Env,
) -> Result<Content, ReadError> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let kind = kind_of(&name)?;
    let meta = std::fs::metadata(path)
        .map_err(|e| ReadError::new(ErrorKind::Io, format!("{name} could not be opened: {e}")))?;
    if !meta.is_file() {
        return Err(ReadError::new(
            ErrorKind::Io,
            format!("{name} is not a file"),
        ));
    }
    if meta.len() > limits.file_bytes {
        return Err(too_large(&name, meta.len(), limits.file_bytes));
    }
    if kind == Kind::Geo {
        // A shapefile reads the files beside it.
        let (p, l) = (path.to_path_buf(), limits.clone());
        let n = name.clone();
        return guarded(&name, limits.time, move || geo::describe(&n, &p, &l));
    }
    let bytes = std::fs::read(path)
        .map_err(|e| ReadError::new(ErrorKind::Io, format!("{name} could not be read: {e}")))?;
    read(&name, bytes, range, limits, env)
}

/// Reads a file's bytes, statistical-package files included: Python gets a private copy
/// (`stats`), never the path the bytes came from.
pub fn read(
    name: &str,
    bytes: Vec<u8>,
    range: &Range,
    limits: &Limits,
    env: &Env,
) -> Result<Content, ReadError> {
    if !stats::is_stats(name) {
        return read_bytes(name, bytes, range, limits);
    }
    let size = bytes.len() as u64;
    if size > limits.file_bytes {
        return Err(too_large(name, size, limits.file_bytes));
    }
    stats::read(name, &bytes, range, limits, env.python.as_deref())
}

/// Describes a geospatial dataset from its bytes and the files it is read with, by extension:
/// a shapefile's `dbf` (needed) and `prj`, an ASCII grid's `prj`. Others go as [`read_bytes`].
/// For a caller that checks and reads every file itself.
pub fn read_dataset(
    name: &str,
    bytes: Vec<u8>,
    parts: Vec<(String, Vec<u8>)>,
    limits: &Limits,
) -> Result<Content, ReadError> {
    let size = bytes.len() as u64;
    if size > limits.file_bytes {
        return Err(too_large(name, size, limits.file_bytes));
    }
    let (n, l) = (name.to_owned(), limits.clone());
    guarded(name, limits.time, move || {
        let mut c = geo::describe_parts(&n, &bytes, &parts, &l)?;
        c.bytes = size;
        Ok(c)
    })
}

/// Reads a file's bytes (a pasted or dropped file). Shapefiles need a path, and
/// statistical-package files Python ([`read`]).
pub fn read_bytes(
    name: &str,
    bytes: Vec<u8>,
    range: &Range,
    limits: &Limits,
) -> Result<Content, ReadError> {
    let kind = kind_of(name)?;
    let size = bytes.len() as u64;
    if size > limits.file_bytes {
        return Err(too_large(name, size, limits.file_bytes));
    }
    let (n, r, l) = (name.to_owned(), range.clone(), limits.clone());
    guarded(name, limits.time, move || {
        let mut c = match kind {
            Kind::Text => text::read(&n, &bytes, &r, &l),
            Kind::Pdf => pdf::read(&n, &bytes, &r, &l),
            Kind::Table if stats::is_stats(&n) => Err(ReadError::new(
                ErrorKind::Unsupported,
                format!("{n} has to be read from a file on disk; attach it with the paperclip"),
            )),
            Kind::Table => table::read(&n, &bytes, &r, &l),
            Kind::Spreadsheet => table::read_spreadsheet(&n, &bytes, &r, &l),
            Kind::Document => document::read(&n, &bytes, &r, &l),
            Kind::Image => image::read(&n, &bytes, &l),
            Kind::Geo => geo::describe_bytes(&n, &bytes, &l),
        }?;
        c.bytes = size;
        Ok(c)
    })
}

/// Column types, missing counts and simple summaries of a table or a sheet, from at most
/// `limits.describe_rows` rows.
pub fn describe_path(
    path: &Path,
    sheet: Option<&str>,
    limits: &Limits,
    env: &Env,
) -> Result<TableSummary, ReadError> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    describable(&name)?;
    let meta = std::fs::metadata(path)
        .map_err(|e| ReadError::new(ErrorKind::Io, format!("{name} could not be opened: {e}")))?;
    if meta.len() > limits.file_bytes {
        return Err(too_large(&name, meta.len(), limits.file_bytes));
    }
    let bytes = std::fs::read(path)
        .map_err(|e| ReadError::new(ErrorKind::Io, format!("{name} could not be read: {e}")))?;
    describe(&name, bytes, sheet, limits, env)
}

/// The kind of a file `data.describe` summarizes, or why it is refused.
fn describable(name: &str) -> Result<Kind, ReadError> {
    let kind = kind_of(name)?;
    if !matches!(kind, Kind::Table | Kind::Spreadsheet) {
        return Err(ReadError::new(
            ErrorKind::Unsupported,
            format!("{name} is not a table; data.describe summarizes tables and spreadsheets"),
        ));
    }
    Ok(kind)
}

/// [`describe_path`] for a file's bytes.
pub fn describe(
    name: &str,
    bytes: Vec<u8>,
    sheet: Option<&str>,
    limits: &Limits,
    env: &Env,
) -> Result<TableSummary, ReadError> {
    let kind = describable(name)?;
    let size = bytes.len() as u64;
    if size > limits.file_bytes {
        return Err(too_large(name, size, limits.file_bytes));
    }
    if stats::is_stats(name) {
        return stats::describe(name, &bytes, limits, env.python.as_deref());
    }
    let (n, s, l) = (name.to_owned(), sheet.map(str::to_owned), limits.clone());
    guarded(name, limits.time, move || {
        let t = if kind == Kind::Spreadsheet {
            table::load_sheet(&n, &bytes, s.as_deref(), 0, l.describe_rows, &l)?
        } else {
            table::load(&n, &bytes, 0, l.describe_rows, &l)?
        };
        Ok(table::summarize(&n, &t))
    })
}

/// Cuts `text` to at most `max` bytes at a character boundary, and says how much was left
/// out.
pub(crate) fn cut(text: &mut String, max: usize, notes: &mut Vec<String>) {
    if text.len() > max {
        let mut at = max;
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        let more = text.len() - at;
        text.truncate(at);
        notes.push(format!("{more} more bytes not sent"));
    }
}

#[cfg(test)]
mod tests;
