//! Another language's process, for the `py` and `sr` extensions: the
//! native engine starts the language with a script of its own, sends it requests, reads its
//! answers, and prints what the language's code prints. NetLogo's extensions do the same with
//! scripts of their own over a socket; this protocol is the engine's own (nothing taken).
//!
//! Each request is a line on the process's standard input: JSON for Python, R code for R. Each
//! answer is a line on its standard output (Python's script) or standard error (R's): the
//! token the engine gave the script, the number of ends of output that come with the answer,
//! and then a JSON object. What the code prints, on either stream, is printed; before each
//! answer the script ends what the code printed on its other stream with a line that ends with
//! the token, unless it can't (R's output may be sunk elsewhere), which the number says. So the
//! engine prints all of a request's output, as lines, before the code that sent the request
//! goes on.

use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use crate::platform::Instant;

use crate::eval::Io;

use super::json::Json;

/// The program a name runs: a name without a folder is the first file of that name in the
/// system path's folders (on Windows with `.exe` when the name has no extension), as Java finds
/// it for NetLogo. Rust's own search looks first in the folder of the program running, where
/// the engine's host may have a program of the same name (the repository's own examples have a
/// `python`).
fn on_path(program: &std::ffi::OsStr) -> std::path::PathBuf {
    let name = Path::new(program);
    if name.is_absolute() || name.components().count() != 1 {
        return name.to_path_buf();
    }
    let file = match name.extension() {
        None if cfg!(windows) => name.with_extension("exe"),
        _ => name.to_path_buf(),
    };
    std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| dir.join(&file))
        // The link's own metadata: Windows's aliases of store apps are links that can't be
        // followed.
        .find(|candidate| std::fs::symlink_metadata(candidate).is_ok_and(|m| !m.is_dir()))
        .unwrap_or_else(|| name.to_path_buf())
}

/// A command for a program found as [`on_path`] finds it, which on Windows opens no console
/// window, as Java starts programs for NetLogo.
pub(super) fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(on_path(program.as_ref()));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// What a process sent: an answer, a line of output, the end of a request's output, or that
/// one of its outputs closed. An answer and an end come with the start of a line not yet
/// finished before them.
enum Event {
    Answer(String, String),
    Output(String),
    End(String),
    Closed,
}

/// Why a request got no answer.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Failure {
    /// The code halted while the process worked; its answer is still to come.
    Halted,
    /// The process ended (it may have printed why).
    Ended,
    /// An earlier answer hadn't come within a second.
    Busy,
}

/// A language's process, its script running.
pub(crate) struct Process {
    child: Child,
    /// The script's input; closing it ends the script.
    requests: Option<ChildStdin>,
    events: Receiver<Event>,
    /// Requests whose answers haven't come, because the code halted while it waited.
    unanswered: usize,
    /// The start of a line the process hasn't finished printing.
    partial: String,
}

impl fmt::Debug for Process {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Process({})", self.child.id())
    }
}

impl Drop for Process {
    /// Closes the script's input, which ends it, and ends the process if it doesn't end soon.
    // In a web page (wasm32) a process's input has nothing to close; there is no process.
    #[cfg_attr(target_arch = "wasm32", allow(clippy::drop_non_drop))]
    fn drop(&mut self) {
        drop(self.requests.take());
        let end = Instant::now() + Duration::from_millis(500);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
                _ => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A token no output will hold by chance: 32 hexadecimal digits from the process's own
/// random keys, not the model's generator.
fn token() -> String {
    (0..2)
        .map(|i| {
            let mut h = RandomState::new().build_hasher();
            h.write_u64(i);
            h.write_u128(crate::platform::unix_nanos());
            format!("{:016x}", h.finish())
        })
        .collect()
}

/// A line read from a stream, without its line break, as text.
fn read_line(reader: &mut impl BufRead) -> Option<String> {
    let mut bytes = Vec::new();
    match reader.read_until(b'\n', &mut bytes) {
        Ok(0) | Err(_) => None,
        Ok(_) => {
            if bytes.last() == Some(&b'\n') {
                bytes.pop();
            }
            if bytes.last() == Some(&b'\r') {
                bytes.pop();
            }
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
    }
}

/// Reads one of the process's outputs: what the code prints, the ends of the requests'
/// output, and the answers.
fn read_stream(stream: impl Read, token: String, events: Sender<Event>) {
    let mut reader = BufReader::new(stream);
    while let Some(line) = read_line(&mut reader) {
        let event = match line.find(&token) {
            Some(at) if at + token.len() == line.len() => Event::End(line[..at].to_owned()),
            Some(at) => Event::Answer(line[..at].to_owned(), line[at + token.len()..].to_owned()),
            None => Event::Output(line),
        };
        if events.send(event).is_err() {
            return;
        }
    }
    let _ = events.send(Event::Closed);
}

/// The host's flag that halts the running code ([`crate::Model::set_halt`]).
pub(super) type Halt = Option<Arc<AtomicBool>>;

fn halted(halt: &Halt) -> bool {
    halt.as_ref().is_some_and(|h| h.load(Ordering::Relaxed))
}

/// What came of waiting for an answer.
enum Waited {
    Answer(String),
    Failed(Failure),
}

impl Process {
    /// Starts `program` with `arguments`, then `script_arguments` and the token, in `folder`,
    /// with these environment variables added, and waits for the script's first answer.
    pub(super) fn start(
        program: &str,
        arguments: &[String],
        script_arguments: &[&str],
        environment: &[(&str, &str)],
        folder: &Path,
        halt: &Halt,
    ) -> Result<(Process, Json), Start> {
        let token = token();
        let mut child = command(program)
            .args(arguments)
            .args(script_arguments)
            .arg(&token)
            .envs(environment.iter().copied())
            .current_dir(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(Start::Spawn)?;
        let (sender, events) = mpsc::channel();
        let stdout = child.stdout.take().expect("a piped standard output");
        let stderr = child.stderr.take().expect("a piped standard error");
        let (out_token, out_events) = (token.clone(), sender.clone());
        std::thread::spawn(move || read_stream(stdout, out_token, out_events));
        std::thread::spawn(move || read_stream(stderr, token, sender));
        let requests = child.stdin.take();
        let mut process = Process {
            child,
            requests,
            events,
            unanswered: 0,
            partial: String::new(),
        };
        // What it prints before it is ready is kept for the message if it fails.
        let mut printed = String::new();
        let waited = process.receive(
            &mut |line| printed.push_str(&format!("{line}\n")),
            halt,
            None,
        );
        match waited {
            Waited::Answer(text) => match parse(&text) {
                Ok(ready) => Ok((process, ready)),
                Err(_) => Err(Start::Ended(format!("{printed}{text}"))),
            },
            Waited::Failed(Failure::Halted) => Err(Start::Halted),
            Waited::Failed(_) => Err(Start::Ended(printed)),
        }
    }

    /// Sends a request and waits for its answer, printing what the process prints meanwhile.
    /// First come the answers to requests the code halted while waiting for, which have a
    /// second to come.
    pub(super) fn ask(&mut self, io: &mut Io, request: &str) -> Result<Json, Failure> {
        let halt = io.halt.clone();
        let mut print = |line: String| io.print(&format!("{line}\n"), false);
        let deadline = Instant::now() + Duration::from_secs(1);
        while self.unanswered > 0 {
            match self.receive(&mut print, &None, Some(deadline)) {
                Waited::Answer(_) => self.unanswered -= 1,
                Waited::Failed(f) => return Err(f),
            }
        }
        let sent = match &mut self.requests {
            Some(requests) => requests
                .write_all(format!("{request}\n").as_bytes())
                .and_then(|()| requests.flush())
                .is_ok(),
            None => false,
        };
        if !sent {
            // The process ended; what it printed before it did is printed.
            self.receive(&mut print, &None, None);
            return Err(Failure::Ended);
        }
        match self.receive(&mut print, &halt, None) {
            Waited::Answer(text) => parse(&text).map_err(|_| Failure::Ended),
            Waited::Failed(Failure::Halted) => {
                self.unanswered += 1;
                Err(Failure::Halted)
            }
            Waited::Failed(f) => Err(f),
        }
    }

    /// Waits for an answer and the ends of output that come with it, giving each line printed
    /// meanwhile to `print`, until the code halts or the deadline passes.
    fn receive(
        &mut self,
        print: &mut dyn FnMut(String),
        halt: &Halt,
        deadline: Option<Instant>,
    ) -> Waited {
        let mut answer = None;
        // The ends of output the answer says come with it, and those that came.
        let mut expected = 0;
        let mut ends = 0;
        let mut closed = false;
        // When the answer came, or one of the process's outputs closed.
        let mut since: Option<Instant> = None;
        while answer.is_none() || ends < expected {
            match self.events.recv_timeout(Duration::from_millis(20)) {
                Ok(Event::Output(line)) => print(std::mem::take(&mut self.partial) + &line),
                Ok(Event::End(start)) => {
                    self.partial.push_str(&start);
                    ends += 1;
                }
                Ok(Event::Answer(start, text)) => {
                    self.partial.push_str(&start);
                    let mut chars = text.chars();
                    expected = chars.next().and_then(|c| c.to_digit(10)).unwrap_or(0);
                    answer = Some(chars.as_str().to_owned());
                    since.get_or_insert_with(Instant::now);
                }
                Ok(Event::Closed) => {
                    closed = true;
                    since.get_or_insert_with(Instant::now);
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    // The ends of output come with the answer; a process that ended has a
                    // moment to finish printing.
                    if since.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
                        break;
                    }
                    if answer.is_none() && !closed {
                        if halted(halt) {
                            return Waited::Failed(Failure::Halted);
                        }
                        if deadline.is_some_and(|d| Instant::now() >= d) {
                            return Waited::Failed(Failure::Busy);
                        }
                    }
                }
            }
        }
        match answer {
            Some(text) => Waited::Answer(text),
            None => {
                if !self.partial.is_empty() {
                    print(std::mem::take(&mut self.partial));
                }
                Waited::Failed(Failure::Ended)
            }
        }
    }
}

/// Why a process couldn't start.
#[derive(Debug)]
pub(super) enum Start {
    /// The program couldn't be run.
    Spawn(std::io::Error),
    /// It ended before it answered; what it printed.
    Ended(String),
    /// The code halted while it started.
    Halted,
}

/// The JSON of an answer: as JSON's specification has it, and also the `NaN`, `Infinity` and
/// `-Infinity` that Python's json module writes for numbers that aren't finite, and a double
/// exactly as `#` and the 16 hexadecimal digits of its bits, as R's script writes one. Numbers
/// are read as the nearest double, and those too large for one as infinite.
pub(super) fn parse(text: &str) -> Result<Json, String> {
    let mut p = Parser {
        text: text.as_bytes(),
        at: 0,
    };
    let value = p.value()?;
    p.space();
    if p.at < p.text.len() {
        return Err(format!("text after the value at {}", p.at));
    }
    Ok(value)
}

struct Parser<'a> {
    text: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self
            .text
            .get(self.at)
            .is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r'))
        {
            self.at += 1;
        }
    }

    fn eat(&mut self, word: &str) -> bool {
        if self.text[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.space();
        let Some(&c) = self.text.get(self.at) else {
            return Err("no value".into());
        };
        match c {
            b'{' => {
                self.at += 1;
                let mut members = Vec::new();
                self.space();
                if self.eat("}") {
                    return Ok(Json::Object(members));
                }
                loop {
                    self.space();
                    let name = self.string()?;
                    self.space();
                    if !self.eat(":") {
                        return Err(format!("no colon at {}", self.at));
                    }
                    members.push((name, self.value()?));
                    self.space();
                    if self.eat("}") {
                        return Ok(Json::Object(members));
                    }
                    if !self.eat(",") {
                        return Err(format!("no comma at {}", self.at));
                    }
                }
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                self.space();
                if self.eat("]") {
                    return Ok(Json::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    self.space();
                    if self.eat("]") {
                        return Ok(Json::Array(items));
                    }
                    if !self.eat(",") {
                        return Err(format!("no comma at {}", self.at));
                    }
                }
            }
            b'"' => self.string().map(Json::String),
            _ if self.eat("true") => Ok(Json::Bool(true)),
            _ if self.eat("false") => Ok(Json::Bool(false)),
            _ if self.eat("null") => Ok(Json::Null),
            _ if self.eat("NaN") => Ok(Json::Number(f64::NAN)),
            _ if self.eat("Infinity") => Ok(Json::Number(f64::INFINITY)),
            _ if self.eat("-Infinity") => Ok(Json::Number(f64::NEG_INFINITY)),
            b'#' => {
                let bits = self
                    .text
                    .get(self.at + 1..self.at + 17)
                    .and_then(|h| std::str::from_utf8(h).ok())
                    .and_then(|h| u64::from_str_radix(h, 16).ok())
                    .ok_or_else(|| format!("no double at {}", self.at))?;
                self.at += 17;
                Ok(Json::Number(f64::from_bits(bits)))
            }
            _ => {
                let start = self.at;
                while self.text.get(self.at).is_some_and(|c| {
                    c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E')
                }) {
                    self.at += 1;
                }
                let number = std::str::from_utf8(&self.text[start..self.at]).unwrap_or("");
                number
                    .parse::<f64>()
                    .map(Json::Number)
                    .map_err(|_| format!("no value at {start}"))
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        if !self.eat("\"") {
            return Err(format!("no text at {}", self.at));
        }
        let mut out: Vec<u16> = Vec::new();
        let mut text = String::new();
        loop {
            let Some(&c) = self.text.get(self.at) else {
                return Err("text without its end".into());
            };
            self.at += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let Some(&e) = self.text.get(self.at) else {
                        return Err("text without its end".into());
                    };
                    self.at += 1;
                    let unit = match e {
                        b'"' => u16::from(b'"'),
                        b'\\' => u16::from(b'\\'),
                        b'/' => u16::from(b'/'),
                        b'b' => 8,
                        b'f' => 12,
                        b'n' => u16::from(b'\n'),
                        b'r' => u16::from(b'\r'),
                        b't' => u16::from(b'\t'),
                        b'u' => {
                            let hex = self
                                .text
                                .get(self.at..self.at + 4)
                                .and_then(|h| std::str::from_utf8(h).ok())
                                .and_then(|h| u16::from_str_radix(h, 16).ok())
                                .ok_or_else(|| format!("a bad escape at {}", self.at))?;
                            self.at += 4;
                            hex
                        }
                        _ => return Err(format!("a bad escape at {}", self.at)),
                    };
                    out.push(unit);
                }
                _ => {
                    // Plain text up to the next quote or escape, in UTF-8.
                    text.push_str(&String::from_utf16_lossy(&out));
                    out.clear();
                    let start = self.at - 1;
                    while self
                        .text
                        .get(self.at)
                        .is_some_and(|c| !matches!(c, b'"' | b'\\'))
                    {
                        self.at += 1;
                    }
                    text.push_str(&String::from_utf8_lossy(&self.text[start..self.at]));
                }
            }
        }
        text.push_str(&String::from_utf16_lossy(&out));
        Ok(text)
    }
}

/// Text as a JSON string.
pub(super) fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_python_writes() {
        let read = parse(r#"{"value": [1, 2.5, -1e-07, NaN, Infinity, -Infinity, true, null, "a\"é😃b", {"k": []}]}"#)
            .unwrap();
        let Json::Object(members) = read else {
            panic!("an object")
        };
        assert_eq!(members[0].0, "value");
        let Json::Array(items) = &members[0].1 else {
            panic!("an array")
        };
        assert_eq!(items[0], Json::Number(1.0));
        assert_eq!(items[2], Json::Number(-1e-7));
        assert!(matches!(items[3], Json::Number(n) if n.is_nan()));
        assert_eq!(items[4], Json::Number(f64::INFINITY));
        assert_eq!(items[5], Json::Number(f64::NEG_INFINITY));
        assert_eq!(items[8], Json::String("a\"é😃b".into()));
        assert_eq!(
            items[9],
            Json::Object(vec![("k".into(), Json::Array(vec![]))])
        );
        // Too large for a double: infinite, as a double reads it.
        assert_eq!(
            parse(&"9".repeat(400)).unwrap(),
            Json::Number(f64::INFINITY)
        );
        assert_eq!(
            parse("9007199254740993").unwrap(),
            Json::Number(9007199254740992.0)
        );
        assert_eq!(
            parse("[#3fb999999999999a]").unwrap(),
            Json::Array(vec![Json::Number(0.1)])
        );
        assert!(parse("[1,").is_err());
        assert!(parse("{\"a\" 1}").is_err());
    }

    #[test]
    fn quotes_text_for_json() {
        assert_eq!(quoted("a\"b\\c\nd\u{1}é"), "\"a\\\"b\\\\c\\nd\\u0001é\"");
    }
}
