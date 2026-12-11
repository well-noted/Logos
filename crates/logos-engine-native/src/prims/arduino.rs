//! The `arduino` extension's primitives, from its documentation, research
//! into its source (facts only, no code taken) and NetLogo 7.0.4's answers
//! (`crates/logos-native-bridge/tests/arduino.rs`). A serial port at 9600 baud, 8 bits, no
//! parity and one stop bit, opened from Rust (`serial2`): the model writes text and bytes to
//! the board, and a thread reads what the board sends, `name,type,value;` entries (the type `S`
//! for text, `D` for a number), into a table of values the model looks up by name. One port is
//! open at a time, as the extension has it.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
#[cfg_attr(target_arch = "wasm32", allow(unused_imports))]
use std::time::Duration;

use crate::code::Node;
use crate::eval::{Env, Exec, Flow, Machine, Result};
use crate::value::Value;

use super::Prim;
use super::exchange::failed;

/// An `arduino:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArduinoOp {
    Primitives,
    Ports,
    Open,
    Close,
    Get,
    WriteString,
    WriteInt,
    WriteByte,
    IsOpen,
    DebugToArduino,
    DebugFromArduino,
}

const NAMES: &[(&str, ArduinoOp)] = &[
    ("arduino:primitives", ArduinoOp::Primitives),
    ("arduino:ports", ArduinoOp::Ports),
    ("arduino:open", ArduinoOp::Open),
    ("arduino:close", ArduinoOp::Close),
    ("arduino:get", ArduinoOp::Get),
    ("arduino:write-string", ArduinoOp::WriteString),
    ("arduino:write-int", ArduinoOp::WriteInt),
    ("arduino:write-byte", ArduinoOp::WriteByte),
    ("arduino:is-open?", ArduinoOp::IsOpen),
    ("arduino:debug-to-arduino", ArduinoOp::DebugToArduino),
    ("arduino:debug-from-arduino", ArduinoOp::DebugFromArduino),
];

impl ArduinoOp {
    /// The `arduino:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<ArduinoOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// The serial port's speed.
const BAUD: u32 = 9600;

/// How many messages to the board `arduino:debug-to-arduino` keeps.
const SENT_KEPT: usize = 5;

/// How many entries from the board that failed `arduino:debug-from-arduino` keeps: the
/// extension trims the list to 10 before it adds one.
const ERRORS_KEPT: usize = 11;

/// `arduino:primitives`, as NetLogo 7.0.4 reports it.
const PRIMITIVES: [&str; 14] = [
    "reporter:primitives",
    "reporter:ports",
    "reporter:get[Name:String(case-insensitive)]",
    "reporter:is-open?",
    "reporter:debug-to-arduino",
    "reporter:debug-from-arduino",
    "",
    "command:open[Port:String]",
    "command:close",
    "command:write-string[Message:String]",
    "command:write-int[Message:int]",
    "command:write-byte[Message:byte]",
    "",
    "ALSO NOTE: Baud Rate of 9600 is expected",
];

/// A value the board sent.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Reading {
    Text(String),
    Number(f64),
}

/// An entry from the board that couldn't be read: the entry, what was wrong, and the message
/// of the number that couldn't be read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Failed {
    entry: String,
    why: String,
    number: Option<String>,
}

/// What the reading thread and the model share: the values by name (in lower case), and the
/// entries that failed, the latest first.
#[derive(Debug, Default)]
struct Received {
    values: HashMap<String, Reading>,
    failed: VecDeque<Failed>,
}

/// A serial port as the extension uses it: bytes written, and bytes read with a short wait.
pub(crate) trait Line: Send + Sync {
    fn write(&self, bytes: &[u8]) -> io::Result<()>;
    /// Reads what has come, waiting a little for it: 0 bytes when nothing came.
    fn read(&self, buf: &mut [u8]) -> io::Result<usize>;
}

#[cfg(not(target_arch = "wasm32"))]
struct Serial(serial2::SerialPort);

#[cfg(not(target_arch = "wasm32"))]
impl Line for Serial {
    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes)
    }

    fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        match self.0.read(buf) {
            Err(e) if e.kind() == io::ErrorKind::TimedOut => Ok(0),
            other => other,
        }
    }
}

/// An open port and the thread reading it.
struct Port {
    line: Arc<dyn Line>,
    stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
}

impl Port {
    fn close(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

impl Drop for Port {
    fn drop(&mut self) {
        self.close();
    }
}

/// The extension's state in a model: its port, the values the board sent, and the messages.
pub(crate) struct Arduino {
    port: Option<Port>,
    received: Arc<Mutex<Received>>,
    sent: VecDeque<String>,
}

impl std::fmt::Debug for Arduino {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Arduino")
            .field("open", &self.port.is_some())
            .finish()
    }
}

impl Default for Arduino {
    fn default() -> Arduino {
        let mut received = Received::default();
        // The extension puts its speed in the table under a name `arduino:get` can't find,
        // as it looks names up in lower case.
        received
            .values
            .insert("BaudRate".into(), Reading::Number(f64::from(BAUD)));
        Arduino {
            port: None,
            received: Arc::new(Mutex::new(received)),
            sent: VecDeque::new(),
        }
    }
}

fn lock(received: &Mutex<Received>) -> MutexGuard<'_, Received> {
    received.lock().unwrap_or_else(|e| e.into_inner())
}

impl Arduino {
    /// Starts reading `line`, the port now open.
    fn attach(&mut self, line: Arc<dyn Line>) {
        let stop = Arc::new(AtomicBool::new(false));
        let reader = {
            let (line, stop, received) = (line.clone(), stop.clone(), self.received.clone());
            std::thread::Builder::new()
                .name("arduino".into())
                .spawn(move || read(&*line, &stop, &received))
                .ok()
        };
        self.port = Some(Port { line, stop, reader });
    }

    fn line(&self) -> Result<&Arc<dyn Line>> {
        self.port
            .as_ref()
            .map(|p| &p.line)
            .ok_or_else(|| failed("Serial Port not Open"))
    }

    /// Writes to the board and keeps a note of it, `kind` and what was written.
    fn send(&mut self, bytes: &[u8], kind: char, shown: String) -> Result<()> {
        self.line()?
            .write(bytes)
            .map_err(|e| failed(format!("Error in writing: {e}")))?;
        if self.sent.len() >= SENT_KEPT {
            self.sent.truncate(SENT_KEPT - 1);
        }
        self.sent.push_front(format!("{kind}:{shown}"));
        Ok(())
    }
}

/// The reading thread: what the board sends, a chunk at a time, read into entries until the
/// port is closed or fails.
fn read(line: &dyn Line, stop: &AtomicBool, received: &Mutex<Received>) {
    let mut pending = String::new();
    let mut buf = [0u8; 256];
    while !stop.load(Ordering::Relaxed) {
        match line.read(&mut buf) {
            Ok(0) => {}
            // A byte a character, as Java's serial library reads them on most systems.
            Ok(n) => {
                pending.extend(buf[..n].iter().map(|&b| char::from(b)));
                let entries = take_entries(&mut pending);
                let mut received = lock(received);
                for entry in entries {
                    match parse(&entry) {
                        Ok((name, value)) => {
                            received.values.insert(name, value);
                        }
                        Err(f) => {
                            received.failed.truncate(ERRORS_KEPT - 1);
                            received.failed.push_front(f);
                        }
                    }
                }
            }
            Err(_) => break,
        }
    }
}

/// The complete entries in `pending` (each ended by `;`, empty ones skipped), leaving what
/// follows the last.
fn take_entries(pending: &mut String) -> Vec<String> {
    let Some(end) = pending.rfind(';') else {
        return Vec::new();
    };
    let entries = pending[..end]
        .split(';')
        .filter(|e| !e.is_empty())
        .map(String::from)
        .collect();
    pending.drain(..=end);
    entries
}

/// An entry `name,type,value`: the name in lower case, and the value, text for the type `S`
/// and a number for `D` (either case). A comma in a value is written `\,`.
fn parse(entry: &str) -> std::result::Result<(String, Reading), Failed> {
    let failure = |why: String, number: Option<String>| Failed {
        entry: entry.into(),
        why,
        number,
    };
    // Java's split drops the empty fields at the end.
    let mut fields: Vec<&str> = entry.split(',').collect();
    while fields.last() == Some(&"") {
        fields.pop();
    }
    let value = if fields.len() == 3 {
        fields[2].to_string()
    } else {
        // The fields after the type, joined again where a field ends with a backslash.
        let mut joined: Vec<String> = Vec::new();
        for field in fields.iter().skip(2) {
            match joined.last_mut() {
                Some(last) if last.ends_with('\\') => {
                    last.pop();
                    last.push(',');
                    last.push_str(field);
                }
                _ => joined.push((*field).to_string()),
            }
        }
        if joined.len() != 1 {
            return Err(failure(
                "Arduino values must have three comma-separated fields".into(),
                None,
            ));
        }
        joined.remove(0)
    };
    let name = fields[0].to_lowercase();
    let kind = fields[1].to_uppercase().chars().next();
    match kind {
        Some('S') => Ok((name, Reading::Text(value))),
        Some('D') => match java_double(&value) {
            Some(n) => Ok((name, Reading::Number(n))),
            None => Err(failure(
                "Cannot parse number".into(),
                Some(if value.trim().is_empty() {
                    "empty String".into()
                } else {
                    format!("For input string: \"{value}\"")
                }),
            )),
        },
        other => Err(failure(
            format!(
                "Unknown type '{}' for value '{name}'",
                other.map(String::from).unwrap_or_default()
            ),
            None,
        )),
    }
}

/// A number as Java's `Double.parseDouble` reads it: around spaces, with `NaN`, `Infinity`
/// and a `d` or `f` at the end allowed.
fn java_double(text: &str) -> Option<f64> {
    let text = text.trim_matches(|c: char| c <= ' ');
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    match body {
        "NaN" => return Some(f64::NAN),
        "Infinity" => return Some(sign * f64::INFINITY),
        _ => {}
    }
    let body = body.strip_suffix(['d', 'D', 'f', 'F']).unwrap_or(body);
    let plain = !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        && body
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '.');
    if !plain {
        return None;
    }
    body.parse::<f64>().ok().map(|n| sign * n)
}

/// The serial ports the system has, in the order Java's serial library lists them: by name,
/// any case, numbers by their value.
#[cfg(not(target_arch = "wasm32"))]
fn ports() -> Vec<String> {
    let mut names: Vec<String> = serial2::SerialPort::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.display().to_string())
        .collect();
    names.sort_by(|a, b| natural(a, b));
    names.dedup();
    names
}

/// Names compared as people read them: letters in any case, a run of digits as its number.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut n: u128 = 0;
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        n = n
                            .saturating_mul(10)
                            .saturating_add(u128::from(c as u8 - b'0'));
                        it.next();
                    }
                    n
                };
                let (m, n) = (number(&mut x), number(&mut y));
                if m != n {
                    return m.cmp(&n);
                }
            }
            (Some(c), Some(d)) => {
                let (c, d) = (c.to_ascii_lowercase(), d.to_ascii_lowercase());
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Opens the serial port `name` at the extension's settings, or says why not as Java's serial
/// library does.
#[cfg(not(target_arch = "wasm32"))]
fn open_serial(name: &str) -> std::result::Result<Arc<dyn Line>, String> {
    let why = |kind: &str| {
        format!("Port name - {name}; Method name - openPort(); Exception type - {kind}.")
    };
    let mut port = serial2::SerialPort::open(name, BAUD).map_err(|e| {
        why(match e.kind() {
            io::ErrorKind::NotFound => "Port not found",
            // Windows refuses a port another program has open.
            io::ErrorKind::PermissionDenied if cfg!(windows) => "Port busy",
            io::ErrorKind::PermissionDenied => "Permission denied",
            io::ErrorKind::ResourceBusy => "Port busy",
            _ => "Incorrect serial port",
        })
    })?;
    port.set_read_timeout(Duration::from_millis(50))
        .map_err(|_| why("Incorrect serial port"))?;
    Ok(Arc::new(Serial(port)))
}

/// A web page has no serial ports (`crate::platform`).
#[cfg(target_arch = "wasm32")]
fn ports() -> Vec<String> {
    Vec::new()
}

/// A web page has no serial ports (`crate::platform`).
#[cfg(target_arch = "wasm32")]
fn open_serial(_name: &str) -> std::result::Result<Arc<dyn Line>, String> {
    Err(crate::platform::not_in_a_web_page("arduino:open"))
}

/// A number's whole part as Java's `intValue` takes it.
fn int_value(n: f64) -> i32 {
    n as i32
}

impl Machine<'_> {
    pub(super) fn exec_arduino(&mut self, op: ArduinoOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Arduino(op);
        match op {
            ArduinoOp::Open => {
                let arduino = self.io.arduino.get_or_insert_default();
                if arduino.port.is_some() {
                    return Err(failed("Port is already open"));
                }
                let name = self.string_arg(prim, args, 0, env)?;
                let line = open_serial(&name)
                    .map_err(|why| failed(format!("Error in opening port: {why}")))?;
                self.io.arduino.get_or_insert_default().attach(line);
            }
            ArduinoOp::Close => match self.io.arduino.as_mut().and_then(|a| a.port.take()) {
                Some(mut port) => port.close(),
                None => return Err(failed("Serial Port not Open")),
            },
            ArduinoOp::WriteString | ArduinoOp::WriteInt | ArduinoOp::WriteByte => {
                let arduino = self.io.arduino.get_or_insert_default();
                arduino.line()?;
                match op {
                    ArduinoOp::WriteString => {
                        let text = self.string_arg(prim, args, 0, env)?;
                        let arduino = self.io.arduino.get_or_insert_default();
                        arduino.send(text.as_bytes(), 's', text.to_string())?;
                    }
                    // An int as one byte, its lowest, as Java's serial library writes it.
                    _ => {
                        let n = int_value(self.number_arg(prim, args, 0, env)?);
                        let arduino = self.io.arduino.get_or_insert_default();
                        let (kind, shown) = match op {
                            ArduinoOp::WriteInt => ('i', n.to_string()),
                            _ => ('b', (n as i8).to_string()),
                        };
                        arduino.send(&[n as u8], kind, shown)?;
                    }
                }
            }
            _ => unreachable!("{op:?} is a reporter"),
        }
        Ok(Flow::Next)
    }

    pub(super) fn eval_arduino(&mut self, op: ArduinoOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Arduino(op);
        let strings = |items: &mut dyn Iterator<Item = String>| {
            Value::list(items.map(|s| Value::string(&s)).collect())
        };
        Ok(match op {
            ArduinoOp::Primitives => strings(&mut PRIMITIVES.iter().map(|s| s.to_string())),
            ArduinoOp::Ports => strings(&mut ports().into_iter()),
            ArduinoOp::IsOpen => {
                Value::Boolean(self.io.arduino.as_ref().is_some_and(|a| a.port.is_some()))
            }
            ArduinoOp::Get => {
                let name = self.string_arg(prim, args, 0, env)?.to_lowercase();
                let arduino = self.io.arduino.get_or_insert_default();
                match lock(&arduino.received).values.get(&name) {
                    Some(Reading::Text(t)) => Value::string(t),
                    Some(Reading::Number(n)) => Value::Number(*n),
                    None => Value::Boolean(false),
                }
            }
            ArduinoOp::DebugToArduino => {
                let arduino = self.io.arduino.get_or_insert_default();
                strings(&mut arduino.sent.iter().cloned())
            }
            ArduinoOp::DebugFromArduino => {
                let arduino = self.io.arduino.get_or_insert_default();
                let failed = lock(&arduino.received).failed.clone();
                Value::list(
                    failed
                        .into_iter()
                        .map(|f| {
                            let mut item = vec![Value::string(&f.entry), Value::string(&f.why)];
                            item.extend(f.number.map(|n| Value::string(&n)));
                            Value::list(item)
                        })
                        .collect(),
                )
            }
            _ => unreachable!("{op:?} is a command"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// A board on the other end of a pretend port: what the model writes comes out of
    /// `written`, and what is put into `board` the model reads.
    struct Pretend {
        written: Mutex<Vec<u8>>,
        board: Mutex<mpsc::Receiver<Vec<u8>>>,
    }

    impl Line for Pretend {
        fn write(&self, bytes: &[u8]) -> io::Result<()> {
            self.written.lock().unwrap().extend_from_slice(bytes);
            Ok(())
        }

        fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
            match self
                .board
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_millis(10))
            {
                Ok(bytes) => {
                    buf[..bytes.len()].copy_from_slice(&bytes);
                    Ok(bytes.len())
                }
                Err(mpsc::RecvTimeoutError::Timeout) => Ok(0),
                Err(mpsc::RecvTimeoutError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
            }
        }
    }

    #[test]
    fn entries_as_the_extension_reads_them() {
        let ok = |e: &str| parse(e).unwrap();
        assert_eq!(ok("abc,s,def"), ("abc".into(), Reading::Text("def".into())));
        assert_eq!(ok("ABC,S,def"), ("abc".into(), Reading::Text("def".into())));
        assert_eq!(ok("abc,D,123"), ("abc".into(), Reading::Number(123.0)));
        assert_eq!(
            ok("abc,d, -1.5e2 "),
            ("abc".into(), Reading::Number(-150.0))
        );
        assert_eq!(
            ok("abc,s,d\\,e\\,f"),
            ("abc".into(), Reading::Text("d,e,f".into()))
        );
        assert_eq!(
            ok("abc,s,d\\f"),
            ("abc".into(), Reading::Text("d\\f".into()))
        );
        let failed = |e: &str| parse(e).unwrap_err();
        let fields = "Arduino values must have three comma-separated fields";
        for entry in ["", "abc,", "abc,s,def,bar", "abc,s,def\\,bar,qux"] {
            assert_eq!(failed(entry).why, fields, "{entry}");
        }
        assert_eq!(failed("abc,J,qux").why, "Unknown type 'J' for value 'abc'");
        assert_eq!(failed("abc,,1").why, "Unknown type '' for value 'abc'");
        let number = failed("A,D,ABC");
        assert_eq!(number.why, "Cannot parse number");
        assert_eq!(number.number.as_deref(), Some("For input string: \"ABC\""));
        let mut pending = String::from(";;abc,d,1;def,;rest");
        assert_eq!(take_entries(&mut pending), vec!["abc,d,1", "def,"]);
        assert_eq!(pending, "rest");
    }

    #[test]
    fn ports_in_the_order_java_lists_them() {
        let mut names = vec!["COM10", "com2", "COM1", "/dev/ttyUSB10", "/dev/ttyUSB9"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(
            names,
            vec!["/dev/ttyUSB9", "/dev/ttyUSB10", "COM1", "com2", "COM10"]
        );
    }

    #[test]
    fn writes_and_reads_through_a_port() {
        let (board, from_board) = mpsc::channel();
        let line = Arc::new(Pretend {
            written: Mutex::default(),
            board: Mutex::new(from_board),
        });
        let mut arduino = Arduino::default();
        arduino.attach(line.clone());
        for (i, text) in ["a", "b", "c", "d", "e", "f"].iter().enumerate() {
            arduino.send(text.as_bytes(), 's', (*text).into()).unwrap();
            assert_eq!(arduino.sent.len(), (i + 1).min(SENT_KEPT));
        }
        assert_eq!(arduino.sent, ["s:f", "s:e", "s:d", "s:c", "s:b"]);
        assert_eq!(*line.written.lock().unwrap(), b"abcdef");
        // Entries split across reads, and failures kept latest first.
        board.send(b"light,D,51".to_vec()).unwrap();
        board.send(b"2;name,S,gogo;".to_vec()).unwrap();
        for i in 0..12 {
            board.send(format!("bad{i};").into_bytes()).unwrap();
        }
        let deadline = crate::platform::Instant::now() + Duration::from_secs(5);
        loop {
            let received = lock(&arduino.received);
            if received.failed.len() == ERRORS_KEPT && received.failed[0].entry == "bad11" {
                assert_eq!(received.values["light"], Reading::Number(512.0));
                assert_eq!(received.values["name"], Reading::Text("gogo".into()));
                assert_eq!(received.failed[ERRORS_KEPT - 1].entry, "bad1");
                break;
            }
            drop(received);
            assert!(
                crate::platform::Instant::now() < deadline,
                "the reads never came"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        arduino.port.take().unwrap().close();
        assert!(arduino.line().is_err());
    }
}
