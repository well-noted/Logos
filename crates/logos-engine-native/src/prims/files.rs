//! Reading and writing files, and `read-from-string`, which reads a value the same way.
//!
//! A file name is found in the model's folder ([`crate::Model::set_directory`]), as NetLogo
//! finds it. `file-open` makes a file the current one; what it is opened for is decided by the
//! first thing done with it, as in NetLogo: a read loads it whole, and the reads go on from
//! where the last one ended; a write adds to its end through a buffer of 8192 bytes, as Java's
//! file writer has it, so what is written reaches the file when the buffer overflows, at
//! `file-flush`, `file-close` and `file-close-all`, and is lost if the file is never closed
//! (NetLogo 7.0.4's). A file used for reading takes no writes and the reverse. `file-delete`
//! deletes a file that is not open. Each write is a value as `print`, `write`, `type` and
//! `show` do.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::code::Node;
use crate::dump::dump;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::value::Value;

use super::Prim;

/// The size of Java's encoder buffer, which a file writer fills before it writes.
const BUFFER: usize = 8192;

/// The files `file-open` has opened, by the path as it was given, and which of them is current.
#[derive(Debug, Default)]
pub struct Files {
    open: HashMap<String, OpenFile>,
    current: Option<String>,
}

/// An open file, for reading or writing as its first use decided.
#[derive(Debug)]
struct OpenFile {
    path: PathBuf,
    state: State,
}

#[derive(Debug)]
enum State {
    /// Opened and not used yet.
    Fresh,
    Read(Reading),
    Write(Writing),
}

/// A file being read: its text (as Java decodes it, a replacement character for what is not
/// UTF-8), how far the reads have got (a byte offset), and whether the last read was of a value
/// (after which white space left counts as the end).
#[derive(Debug, Default)]
struct Reading {
    text: String,
    at: usize,
    values: bool,
}

/// A file being added to: the file, and the bytes not written yet.
#[derive(Debug)]
struct Writing {
    file: std::fs::File,
    buffer: Vec<u8>,
}

impl Writing {
    /// Adds text as Java's `StreamEncoder` does: whole characters go into the buffer, and when
    /// the next does not fit the buffer is written out first.
    fn write(&mut self, mut text: &str) -> std::io::Result<()> {
        loop {
            let room = BUFFER - self.buffer.len();
            if text.len() <= room {
                self.buffer.extend_from_slice(text.as_bytes());
                return Ok(());
            }
            let fits = text.floor_char_boundary(room);
            self.buffer.extend_from_slice(&text.as_bytes()[..fits]);
            self.flush()?;
            text = &text[fits..];
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if !self.buffer.is_empty() {
            self.file.write_all(&self.buffer)?;
            self.buffer.clear();
        }
        self.file.flush()
    }
}

impl Files {
    /// Closes the file with this key, writing what it holds.
    fn close(&mut self, key: &str) {
        if let Some(file) = self.open.remove(key)
            && let State::Write(mut w) = file.state
        {
            let _ = w.flush();
        }
        if self.current.as_deref() == Some(key) {
            self.current = None;
        }
    }

    /// Whether a file is open that is this path.
    fn has(&self, path: &Path) -> bool {
        self.open.contains_key(&key_of(path))
    }
}

/// How a path is kept in [`Files`]: as written.
fn key_of(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The path as an error of NetLogo's names it: absolute, with the platform's separators.
fn shown(path: &Path) -> String {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let text = absolute.to_string_lossy().into_owned();
    // No separator at the end, as Java's `File` has it (but the root keeps its own).
    let text = match text.trim_end_matches(['/', '\\']) {
        "" => text.clone(),
        t if t.ends_with(':') => text.clone(),
        t => t.to_owned(),
    };
    if cfg!(windows) {
        text.trim_start_matches(r"\\?\").replace('/', r"\")
    } else {
        text
    }
}

/// `name` in the folder `dir`, as NetLogo puts a file name in its current directory: a name
/// that is absolute where the program runs is used as it is; any other is joined to the folder.
/// On Windows a name such as `/data/x.asc` (a root but no drive) isn't absolute, for NetLogo as
/// for Java's `File`, so it is found in the folder too, as `data/x.asc`, not at the drive's root.
/// A separator at the end is dropped, as Java's `File` does.
pub(crate) fn in_directory(dir: Option<&std::path::Path>, name: &str) -> PathBuf {
    let name = match name.trim_end_matches(['/', '\\']) {
        "" => name,
        trimmed => trimmed,
    };
    let absolute = std::path::Path::new(name).is_absolute();
    match dir {
        Some(dir) if !absolute => dir.join(name.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(name),
    }
}

const READING_ONLY: &str = "You can only use READING primitives with this file";
const WRITING_ONLY: &str = "You can only use WRITING primitives with this file";

impl Machine<'_> {
    /// The key of the current file, or NetLogo's error for none.
    fn current_key(&self) -> Result<String> {
        self.io.files.current.clone().ok_or_else(Self::none_open)
    }

    fn none_open() -> Error {
        Error::runtime("No file has been opened.")
    }

    fn cannot_be_found(path: &Path) -> Error {
        Error::runtime(format!("The file {} cannot be found", shown(path)))
    }

    /// The current file for writing: opened for it by the first write.
    fn writing(&mut self) -> Result<&mut Writing> {
        let Files { open, current } = &mut self.io.files;
        let key = current.as_ref().ok_or_else(Self::none_open)?;
        let file = open.get_mut(key).expect("an open file");
        if matches!(file.state, State::Fresh) {
            let opened = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&file.path)
                .map_err(|_| Self::cannot_be_found(&file.path))?;
            file.state = State::Write(Writing {
                file: opened,
                buffer: Vec::new(),
            });
        }
        match &mut file.state {
            State::Write(w) => Ok(w),
            _ => Err(Error::runtime(READING_ONLY)),
        }
    }

    /// The current file for reading: loaded by the first read.
    fn reading(&mut self) -> Result<&mut Reading> {
        let key = self.current_key()?;
        let file = self.io.files.open.get_mut(&key).expect("an open file");
        if matches!(file.state, State::Fresh) {
            let bytes = logos_platform_fs::read(&file.path)
                .map_err(|_| Self::cannot_be_found(&file.path))?;
            file.state = State::Read(Reading {
                text: String::from_utf8_lossy(&bytes).into_owned(),
                ..Reading::default()
            });
        }
        match &mut file.state {
            State::Read(r) => Ok(r),
            _ => Err(Error::runtime(WRITING_ONLY)),
        }
    }

    pub(crate) fn exec_files(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        match prim {
            Prim::FileOpen => {
                let name = self.string_arg(prim, args, 0, env)?;
                let path = self.path(&name);
                let key = key_of(&path);
                self.io.files.open.entry(key.clone()).or_insert(OpenFile {
                    path,
                    state: State::Fresh,
                });
                self.io.files.current = Some(key);
            }
            Prim::FileClose => {
                if let Some(key) = self.io.files.current.clone() {
                    self.io.files.close(&key);
                }
            }
            Prim::FileCloseAll => {
                let keys: Vec<String> = self.io.files.open.keys().cloned().collect();
                for key in keys {
                    self.io.files.close(&key);
                }
                self.io.files.current = None;
            }
            Prim::FileWrite | Prim::FilePrint | Prim::FileType | Prim::FileShow => {
                let v = self.arg(args, 0, env)?;
                let (before, readable, after) = match prim {
                    Prim::FileWrite => (Cow::Borrowed(" "), true, ""),
                    Prim::FilePrint => (Cow::Borrowed(""), false, "\n"),
                    Prim::FileType => (Cow::Borrowed(""), false, ""),
                    _ => {
                        let speaker = format!("{}: ", self.speaker(env.agent));
                        (Cow::Owned(speaker), true, "\n")
                    }
                };
                let text: Cow<'_, str> = match &v {
                    Value::String(s) if !readable => Cow::Borrowed(s),
                    v => Cow::Owned(dump(self.world, v, readable)),
                };
                if let Some(e) = super::data::stack_overflow() {
                    return Err(e);
                }
                let w = self.writing()?;
                w.write(&before)
                    .and_then(|()| w.write(&text))
                    .and_then(|()| w.write(after))
                    .map_err(|e| Error::runtime(format!("Can't write the file: {e}")))?;
            }
            Prim::FileFlush => {
                if let Some(key) = self.io.files.current.clone()
                    && let Some(OpenFile {
                        state: State::Write(w),
                        ..
                    }) = self.io.files.open.get_mut(&key)
                {
                    let _ = w.flush();
                }
            }
            // The folder later file names are found in, as NetLogo's current directory: an
            // absolute folder as it is, any other in the current one.
            Prim::SetCurrentDirectory => {
                let name = self.string_arg(prim, args, 0, env)?;
                let dir = self.path(&name);
                self.io.directory = Some(dir);
            }
            Prim::FileDelete => {
                let name = self.string_arg(prim, args, 0, env)?;
                let path = self.path(&name);
                if self.io.files.has(&path) {
                    return Err(Error::runtime("You need to close the file before deletion"));
                }
                if !path.exists() {
                    return Err(Error::runtime("You cannot delete a non-existent file."));
                }
                if path.is_dir() {
                    return Err(Error::runtime("You can only delete files."));
                }
                std::fs::remove_file(&path).map_err(|e| {
                    Error::runtime(format!("Can't delete the file {}: {e}", path.display()))
                })?;
            }
            Prim::ImportWorld => {
                let name = self.string_arg(prim, args, 0, env)?;
                self.import_world(&name)?;
            }
            Prim::ImportPcolors | Prim::ImportPcolorsRgb => {
                let name = self.string_arg(prim, args, 0, env)?;
                self.import_pcolors(&name, prim == Prim::ImportPcolorsRgb)?;
            }
            Prim::ImportDrawing => {
                let name = self.string_arg(prim, args, 0, env)?;
                self.import_drawing(&name)?;
            }
            Prim::ExportWorld => {
                let name = self.string_arg(prim, args, 0, env)?;
                self.export_world(&name)?;
            }
            Prim::ExportPlot => {
                let plot = self.string_arg(prim, args, 0, env)?;
                let name = self.string_arg(prim, args, 1, env)?;
                self.export_plots(Some(&plot), &name)?;
            }
            Prim::ExportAllPlots => {
                let name = self.string_arg(prim, args, 0, env)?;
                self.export_plots(None, &name)?;
            }
            Prim::ExportOutput => {
                let name = self.string_arg(prim, args, 0, env)?;
                self.export_output(&name)?;
            }
            _ => unreachable!("{prim:?} is not a file command"),
        }
        Ok(Flow::Next)
    }

    pub(crate) fn eval_files(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        Ok(match prim {
            Prim::FileExists => {
                let name = self.string_arg(prim, args, 0, env)?;
                Value::Boolean(logos_platform_fs::exists(self.path(&name)))
            }
            Prim::ReadFromString => {
                let text = self.string_arg(prim, args, 0, env)?;
                let mut reader = Reader { text: &text, at: 0 };
                // NetLogo's words for `read-from-string` (7.0.4, recorded): a word that is no
                // constant and an empty string are "a literal value" missing.
                let value = reader
                    .value()
                    .map_err(|e| match &e {
                        Error::Runtime(m) if m.ends_with(" is not a constant.") => {
                            Error::runtime("Expected a literal value.")
                        }
                        _ => e,
                    })?
                    .ok_or_else(|| Error::runtime("Expected a literal value."))?;
                // NetLogo reads one word past the value to see that it is the last.
                reader.skip_space();
                if let Some(message) = token_error(&text[reader.at..]) {
                    return Err(Error::runtime(message));
                }
                if reader.skip_space() < text.len() {
                    return Err(Error::runtime("Extra characters after literal."));
                }
                value
            }
            Prim::FileAtEnd => {
                let r = self.reading()?;
                let rest = &r.text[r.at..];
                // After a value, only white space left is the end; otherwise no text left is.
                Value::Boolean(if r.values {
                    rest.trim().is_empty()
                } else {
                    rest.is_empty()
                })
            }
            Prim::FileReadLine => {
                let r = self.reading()?;
                r.values = false;
                let rest = &r.text[r.at..];
                if rest.is_empty() {
                    return Err(Error::runtime("The end of file has been reached"));
                }
                // As Java's `readLine`: a line ends at a line feed, a carriage return, or both.
                let (line, used) = match rest.find(['\n', '\r']) {
                    Some(i) => {
                        let both = rest.as_bytes()[i] == b'\r'
                            && rest.as_bytes().get(i + 1) == Some(&b'\n');
                        (&rest[..i], i + if both { 2 } else { 1 })
                    }
                    None => (rest, rest.len()),
                };
                let line = Value::string(line);
                r.at += used;
                line
            }
            Prim::FileReadCharacters => {
                let count = self.number_arg(prim, args, 0, env)?.max(0.0) as usize;
                let r = self.reading()?;
                r.values = false;
                let rest = &r.text[r.at..];
                if rest.is_empty() {
                    return Err(Error::runtime("The end of file has been reached"));
                }
                let taken: String = rest.chars().take(count).collect();
                r.at += taken.len();
                Value::String(taken.into())
            }
            Prim::FileRead => {
                let r = self.reading()?;
                let rest = &r.text[r.at..];
                let at_end = if r.values {
                    rest.trim().is_empty()
                } else {
                    rest.is_empty()
                };
                if at_end {
                    return Err(Error::runtime("The end of file has been reached"));
                }
                // White space and comments (`;` to the end of the line) come before a value.
                let mut start = r.at;
                loop {
                    let rest = &r.text[start..];
                    let trimmed = rest.trim_start();
                    start += rest.len() - trimmed.len();
                    if trimmed.starts_with(';') {
                        start += trimmed.find(['\n', '\r']).unwrap_or(trimmed.len());
                    } else {
                        break;
                    }
                }
                let mut reader = Reader {
                    text: &r.text,
                    at: start,
                };
                let found = reader.value();
                let end = reader.at;
                let failed = match found {
                    Ok(Some(value)) => {
                        // The tokenizer reads one character past the value, and keeps it
                        // only if it is not white space.
                        let past = r.text[end..].chars().next().filter(|c| c.is_whitespace());
                        r.at = end + past.map_or(0, char::len_utf8);
                        r.values = true;
                        return Ok(value);
                    }
                    Ok(None) => (
                        "Expected a literal value.".to_owned(),
                        position(&r.text, r.at),
                    ),
                    Err(Error::Runtime(m)) => {
                        let m = if m.ends_with(" is not a constant.") {
                            "Expected a literal value.".to_owned()
                        } else if m.starts_with("invalid escape sequence") {
                            "Illegal character after backslash".to_owned()
                        } else {
                            *m
                        };
                        (m, position(&r.text, start))
                    }
                    Err(other) => return Err(other),
                };
                // A value that can't be read closes the file.
                if let Some(key) = self.io.files.current.clone() {
                    self.io.files.close(&key);
                }
                return Err(Error::runtime(format!(
                    "{} (line number {}, character {})",
                    failed.0, failed.1.0, failed.1.1
                )));
            }
            _ => unreachable!("{prim:?} is not a file reporter"),
        })
    }

    /// A file name as a path: in the current directory (the model's folder, or what
    /// `set-current-directory` gave) unless it is absolute ([`in_directory`]).
    pub(super) fn path(&self, name: &str) -> PathBuf {
        in_directory(self.io.directory.as_deref(), name)
    }
}

/// The line and the column (both from 1, in characters) of a place in text, where a line ends at
/// a line feed, a carriage return or both.
fn position(text: &str, at: usize) -> (usize, usize) {
    let (mut line, mut column, mut after_cr) = (1, 1, false);
    for c in text[..at].chars() {
        match c {
            '\n' => {
                if !after_cr {
                    line += 1;
                }
                column = 1;
                after_cr = false;
            }
            '\r' => {
                line += 1;
                column = 1;
                after_cr = true;
            }
            _ => {
                column += 1;
                after_cr = false;
            }
        }
    }
    // Spaces and tabs that start a line are not counted (NetLogo 7.0.4, recorded).
    let line_start = text[..at].rfind(['\n', '\r']).map_or(0, |i| i + 1);
    if text[line_start..at].chars().all(|c| c == ' ' || c == '\t') {
        column = 1;
    }
    (line, column)
}

/// Reads NetLogo values from text, as `file-read` and `read-from-string` do: numbers,
/// strings in double quotes with NetLogo's escapes, `true`, `false`, `nobody`, and lists of
/// these in brackets, separated by white space. A world file's agents in braces are read with
/// [`Reader::value_with`].
pub(super) struct Reader<'t> {
    pub(super) text: &'t str,
    pub(super) at: usize,
}

/// What a value in braces is read as: `None` when it is not one.
pub(super) type Braces<'b> = &'b dyn Fn(&str) -> Result<Option<Value>>;

impl Reader<'_> {
    /// Skips white space, and reports where the next value starts.
    pub(super) fn skip_space(&mut self) -> usize {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
        self.at
    }

    /// The next value, or `None` at the end of the text.
    fn value(&mut self) -> Result<Option<Value>> {
        self.value_with(&|_| Ok(None))
    }

    /// [`Reader::value`], where a value in braces, as world files write agents and agentsets
    /// (`{dog 4}`, `{breed cats}`), is what `braces` makes of the text inside them. For
    /// `file-read` and `read-from-string` a brace starts a word that is not a constant.
    pub(super) fn value_with(&mut self, braces: Braces) -> Result<Option<Value>> {
        self.skip_space();
        let rest = &self.text[self.at..];
        let Some(first) = rest.chars().next() else {
            return Ok(None);
        };
        // NetLogo makes a word of the text where it reads it, so a word that is no word is the
        // error of the value that stands there, and not of any before it or after it.
        if let Some(message) = token_error(rest) {
            return Err(Error::runtime(message));
        }
        match first {
            '[' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_space();
                    match self.text[self.at..].chars().next() {
                        Some(']') => {
                            self.at += 1;
                            return Ok(Some(Value::list(items)));
                        }
                        Some(_) => items.push(self.value_with(braces)?.expect("text is left")),
                        None => {
                            return Err(Error::runtime(
                                "No closing bracket for this open bracket.",
                            ));
                        }
                    }
                }
            }
            // One value in parentheses is the value, as in code (NetLogo 7.0.4:
            // `read-from-string "[(2) 3]"` is [2 3]; "[1 (2 3)]" is "Expected a closing
            // parenthesis.", "[()]" "Expected a literal value.").
            '(' => {
                self.at += 1;
                self.skip_space();
                if matches!(self.text[self.at..].chars().next(), None | Some(')' | ']')) {
                    return Err(Error::runtime("Expected a literal value."));
                }
                let value = self.value_with(braces)?;
                self.skip_space();
                if !self.text[self.at..].starts_with(')') {
                    return Err(Error::runtime("Expected a closing parenthesis."));
                }
                self.at += 1;
                Ok(value)
            }
            ')' => Err(Error::runtime("Expected a literal value.")),
            '{' => {
                if let Some(end) = closing_brace(rest)
                    && let Some(value) = braces(&rest[1..end])?
                {
                    self.at += end + 1;
                    return Ok(Some(value));
                }
                // A brace starts an agent or an agentset, whose breed comes next (7.0.4,
                // recorded): `{` alone and `{3.5` miss the breed, `{Z` has one that is no
                // agentset, `{{` reaches the end of the text.
                self.at += 1;
                self.skip_space();
                let after = &self.text[self.at..];
                let message = if let Some(message) = token_error(after) {
                    message
                } else if after.starts_with('{') {
                    "End of file reached unexpectedly".to_owned()
                } else {
                    match word_at(after) {
                        w if !w.is_empty()
                            && !starts_like_number(w)
                            && crate::compile::constant(&w.to_ascii_lowercase()).is_none() =>
                        {
                            format!("{} is not an agentset", w.to_uppercase())
                        }
                        _ => "Expected breed".to_owned(),
                    }
                };
                Err(Error::runtime(message))
            }
            '"' => {
                let mut out = String::new();
                let mut chars = rest.char_indices().skip(1);
                while let Some((i, c)) = chars.next() {
                    match c {
                        '"' => {
                            self.at += i + 1;
                            return Ok(Some(Value::String(out.into())));
                        }
                        '\\' => match chars.next().map(|(_, c)| c) {
                            Some('"') => out.push('"'),
                            Some('\\') => out.push('\\'),
                            Some('n') => out.push('\n'),
                            Some('r') => out.push('\r'),
                            Some('t') => out.push('\t'),
                            other => {
                                return Err(Error::runtime(format!(
                                    "invalid escape sequence \\{}",
                                    other.map(String::from).unwrap_or_default()
                                )));
                            }
                        },
                        c => out.push(c),
                    }
                }
                Err(Error::runtime("Closing double quote is missing"))
            }
            _ => self.word(),
        }
    }

    /// A number, `true`, `false` or `nobody`, up to white space, a bracket or a parenthesis.
    fn word(&mut self) -> Result<Option<Value>> {
        let word = word_at(&self.text[self.at..]);
        self.at += word.len();
        // The constants of the language are read as the values they stand for: `true`, `nobody`,
        // `pi`, `e`, the colors (7.0.4, recorded).
        let value = match crate::compile::constant(&word.to_ascii_lowercase()) {
            Some(value) => value,
            None => match word.parse::<f64>() {
                Ok(n) if n.is_finite() && !word.starts_with('+') => Value::Number(n),
                _ => {
                    return Err(Error::runtime(format!("{word} is not a constant.")));
                }
            },
        };
        Ok(Some(value))
    }
}

/// The word at the start of `text`: up to white space, a bracket, a parenthesis, a brace, a
/// quote or a backslash.
fn word_at(text: &str) -> &str {
    text.split(|c: char| {
        c.is_whitespace() || matches!(c, '[' | ']' | '(' | ')' | '{' | '}' | '"' | '\\')
    })
    .next()
    .unwrap_or_default()
}

/// The error of the word at the start of `text` if NetLogo's reader can't make one of it, as it
/// finds it (7.0.4, recorded on every text made of two of 40 pieces): a string not closed, a
/// backslash outside a string, a control character, a word that starts like a number and isn't
/// one ("Illegal number format"; or, when the whole number it starts with is a whole number above
/// 2^53 and under 10^64, in capital `E` or none, "<word> is too large to be represented exactly
/// as an integer in NetLogo"), a number past what a double holds ("Number too large").
fn token_error(text: &str) -> Option<String> {
    let first = text.chars().next()?;
    match first {
        '\\' | '\u{feff}' | '\u{fffd}' => {
            Some("This non-standard character is not allowed.".into())
        }
        c if c.is_control() && !c.is_whitespace() => {
            Some("This non-standard character is not allowed.".into())
        }
        '"' => {
            let mut chars = text.chars().skip(1);
            loop {
                match chars.next() {
                    None => return Some("Closing double quote is missing".into()),
                    Some('\\') => {
                        chars.next();
                    }
                    Some('"') => return None,
                    Some(_) => {}
                }
            }
        }
        '[' | ']' | '(' | ')' | '{' | '}' => None,
        // A control character in a word that starts like a number ends the word NetLogo reads
        // as a number: what is before it is judged first (`12Ã` is "Illegal number format"
        // before the character is met; `9.953` is a number, so the character is the error). A
        // word that starts like a name is "Expected a literal value".
        _ if starts_like_number(word_at(text))
            && word_at(text)
                .chars()
                .any(|c| c.is_control() && !c.is_whitespace()) =>
        {
            let word = word_at(text);
            let cut = word
                .find(|c: char| c.is_control() && !c.is_whitespace())
                .unwrap_or(word.len());
            number_word_error(&word[..cut])
                .or_else(|| Some("This non-standard character is not allowed.".into()))
        }
        _ => number_word_error(word_at(text)),
    }
}

/// Whether the word starts like a number for NetLogo's reader: a digit, or a point and a digit,
/// after a minus sign if there is one (`+5` and `-a` are no numbers).
fn starts_like_number(word: &str) -> bool {
    let body = word.strip_prefix('-').unwrap_or(word);
    let mut b = body.chars();
    match (b.next(), b.next()) {
        (Some(d), _) if d.is_ascii_digit() => true,
        (Some('.'), Some(d)) => d.is_ascii_digit(),
        _ => false,
    }
}

/// [`token_error`] for one word, if it starts like a number: NetLogo 7.0.4's `NumberParser.parse`
/// (read from its bytecode). A word Java's `Double.parseDouble` takes is a number, unless it is
/// infinite ("Number too large") or has no point or exponent and is a whole number past 2^53 in
/// the range of a long ("... is too large to be represented exactly as an integer in NetLogo").
/// Any other word (a number with something after it; digits past a long) is read again by a
/// `DecimalFormat` that takes the longest number the word starts with, and its value as a long
/// (`BigDecimal.longValue`, which keeps only the low 64 bits) says which: past 2^53 either way,
/// "too large", else "Illegal number format".
pub(crate) fn number_word_error(word: &str) -> Option<String> {
    const LIMIT: i64 = 9_007_199_254_740_992;
    if !starts_like_number(word) {
        return None;
    }
    let too_large =
        || format!("{word} is too large to be represented exactly as an integer in NetLogo");
    let refused = |v: i64| !(-LIMIT..=LIMIT).contains(&v);
    if let Ok(value) = word.parse::<f64>() {
        if value.is_infinite() {
            return Some("Number too large".into());
        }
        if word.contains(['.', 'e', 'E']) {
            return None;
        }
        if let Ok(v) = word.parse::<i64>() {
            return refused(v).then(too_large);
        }
    }
    Some(match decimal_format_long(word) {
        Some(v) if refused(v) => too_large(),
        _ => "Illegal number format".into(),
    })
}

/// `DecimalFormat.parse` (en_US, as a `BigDecimal`) of the number a word starts with, as the
/// `long` of `BigDecimal.longValue`: the whole part, truncated, in its low 64 bits. None where the
/// word starts with no number.
fn decimal_format_long(word: &str) -> Option<i64> {
    let b = word.as_bytes();
    let negative = b.first() == Some(&b'-');
    let mut i = usize::from(negative);
    let mut digits = String::new();
    let mut point: Option<usize> = None;
    let mut exponent: i64 = 0;
    while let Some(&c) = b.get(i) {
        match c {
            b'0'..=b'9' => {
                digits.push(c as char);
                i += 1;
            }
            b'.' if point.is_none() => {
                point = Some(digits.len());
                i += 1;
            }
            // A grouping comma that a digit follows is skipped.
            b',' if point.is_none()
                && !digits.is_empty()
                && b.get(i + 1).is_some_and(u8::is_ascii_digit) =>
            {
                i += 1;
            }
            b'E' if !digits.is_empty() => {
                let mut j = i + 1;
                let minus = b.get(j) == Some(&b'-');
                if minus {
                    j += 1;
                }
                let start = j;
                while b.get(j).is_some_and(u8::is_ascii_digit) {
                    j += 1;
                }
                if j > start {
                    let value = word[start..j].parse::<i64>().unwrap_or(i64::MAX / 2);
                    exponent = if minus { -value } else { value };
                }
                break;
            }
            _ => break,
        }
    }
    if digits.is_empty() {
        return None;
    }
    // The whole part is the first `whole` digits, followed by zeros where there are fewer.
    let whole = point.unwrap_or(digits.len()) as i64 + exponent;
    let mut low: u64 = 0;
    if whole > 0 {
        let taken = (whole as usize).min(digits.len());
        for c in digits[..taken].bytes() {
            low = low.wrapping_mul(10).wrapping_add(u64::from(c - b'0'));
        }
        // Zeros past the digits: ten to a power of 64 or more has no bit below 2^64.
        let zeros = whole - taken as i64;
        if zeros >= 64 {
            low = 0;
        } else {
            for _ in 0..zeros {
                low = low.wrapping_mul(10);
            }
        }
    }
    let value = low as i64;
    Some(if negative {
        value.wrapping_neg()
    } else {
        value
    })
}

/// Where the brace that starts `text` closes, past braces inside it and strings.
fn closing_brace(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut string = false;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{BUFFER, Writing, in_directory};
    use std::path::{Path, PathBuf};

    #[test]
    fn a_file_name_is_found_in_the_current_directory_unless_it_is_absolute() {
        let dir = Path::new("models").join("saga");
        assert_eq!(in_directory(Some(&dir), "x.csv"), dir.join("x.csv"));
        assert_eq!(
            in_directory(Some(&dir), "data/x.asc"),
            dir.join("data/x.asc")
        );
        assert_eq!(in_directory(None, "x.csv"), PathBuf::from("x.csv"));
        // A leading slash with no drive: absolute on Linux and macOS, not on Windows, where
        // NetLogo (and Java's File) finds it in the model's folder.
        let slash = in_directory(Some(&dir), "/data/x.asc");
        if cfg!(windows) {
            assert_eq!(slash, dir.join("data/x.asc"));
            assert_eq!(
                in_directory(Some(&dir), r"\data\x.asc"),
                dir.join(r"data\x.asc")
            );
            assert_eq!(
                in_directory(Some(&dir), r"C:\d\x.asc"),
                PathBuf::from(r"C:\d\x.asc")
            );
        } else {
            assert_eq!(slash, PathBuf::from("/data/x.asc"));
        }
    }

    /// A write leaves in the buffer, and puts in the file, what adding its characters one at a
    /// time would, with characters of one to four bytes at the buffer's end.
    #[test]
    fn a_write_fills_the_buffer_with_whole_characters() {
        let path = std::env::temp_dir().join(format!("logos_blocks_{}.txt", std::process::id()));
        let mut w = Writing {
            file: std::fs::File::create(&path).unwrap(),
            buffer: Vec::new(),
        };
        let (mut written, mut held) = (Vec::new(), Vec::<u8>::new());
        for i in 0..3000 {
            let text = match i {
                700 => "é𝄞x".repeat(4000),
                1500 => "x".repeat(BUFFER - w.buffer.len()),
                2200 => "€".repeat(2 * BUFFER),
                _ => ["ab", "é", "€", "𝄞", "", "a€b𝄞", "\n"][i * i % 7].repeat(i % 5),
            };
            w.write(&text).unwrap();
            for c in text.chars() {
                if held.len() + c.len_utf8() > BUFFER {
                    written.append(&mut held);
                }
                held.extend_from_slice(c.to_string().as_bytes());
            }
            assert_eq!(w.buffer, held, "after write {i}");
            let size = std::fs::metadata(&path).unwrap().len();
            assert_eq!(size, written.len() as u64, "after write {i}");
        }
        assert!(written.len() > 5 * BUFFER);
        assert_eq!(std::fs::read(&path).unwrap(), written);
        drop(w);
        let _ = std::fs::remove_file(&path);
    }
}
