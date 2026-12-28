//! The `gogo` extension's primitives, from its documentation, research
//! into its source (facts only, no code taken) and NetLogo 7.0.4's answers
//! (`crates/logos-native-bridge/tests/gogo.rs`). A GoGo Board is a USB HID device (vendor
//! 0x0461, product 0x0020) that takes 64-byte reports, a command in the second byte and its
//! values after, and reports its eight sensors as big-endian 16-bit numbers from its second
//! byte. NetLogo talks to it from a Java process of its own; the engine talks to it from Rust
//! (`hidapi`), with no process. Without a board, as there, writes go nowhere and reads are 0.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::platform::Instant;

use crate::code::Node;
use crate::eval::{Env, Exec, Flow, Machine, Result, UserRequest};
use crate::value::Value;

use super::Prim;
use super::exchange::failed;

/// A `gogo:` primitive the engine runs: the extension's own, and those of its old version,
/// which only say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GogoOp {
    Primitives,
    Init,
    Beep,
    ReadSensors,
    ReadSensor,
    Led,
    TalkToOutputPorts,
    SetOutputPortPower,
    OutputPortOn,
    OutputPortOff,
    OutputPortClockwise,
    OutputPortCounterclockwise,
    TalkToServos,
    SetServo,
    ReadAll,
    SendBytes,
    HowmanyGogos,
    /// A primitive of the extension's old version, by its name.
    Old(&'static str),
}

const NAMES: &[(&str, GogoOp)] = &[
    ("gogo:primitives", GogoOp::Primitives),
    ("gogo:init", GogoOp::Init),
    ("gogo:beep", GogoOp::Beep),
    ("gogo:read-sensors", GogoOp::ReadSensors),
    ("gogo:read-sensor", GogoOp::ReadSensor),
    ("gogo:led", GogoOp::Led),
    ("gogo:talk-to-output-ports", GogoOp::TalkToOutputPorts),
    ("gogo:set-output-port-power", GogoOp::SetOutputPortPower),
    ("gogo:output-port-on", GogoOp::OutputPortOn),
    ("gogo:output-port-off", GogoOp::OutputPortOff),
    ("gogo:output-port-clockwise", GogoOp::OutputPortClockwise),
    (
        "gogo:output-port-counterclockwise",
        GogoOp::OutputPortCounterclockwise,
    ),
    ("gogo:talk-to-servos", GogoOp::TalkToServos),
    ("gogo:set-servo", GogoOp::SetServo),
    ("gogo:read-all", GogoOp::ReadAll),
    ("gogo:send-bytes", GogoOp::SendBytes),
    ("gogo:howmany-gogos", GogoOp::HowmanyGogos),
];

/// The old version's primitives, reporters marked.
const OLD: &[(&str, bool)] = &[
    ("ports", true),
    ("burst-value", true),
    ("close", false),
    ("install", false),
    ("led-off", false),
    ("led-on", false),
    ("open", false),
    ("open?", true),
    ("output-port-coast", false),
    ("output-port-reverse", false),
    ("output-port-thatway", false),
    ("output-port-thisway", false),
    ("ping", true),
    ("sensor", true),
    ("set-burst-mode", false),
    ("stop-burst-mode", false),
];

impl GogoOp {
    /// The `gogo:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<GogoOp> {
        if let Some((_, op)) = NAMES.iter().find(|(n, _)| *n == name) {
            return Some(*op);
        }
        let old = name.strip_prefix("gogo:")?;
        OLD.iter()
            .find(|(n, _)| *n == old)
            .map(|(n, _)| GogoOp::Old(n))
    }

    pub fn name(self) -> String {
        match self {
            GogoOp::Old(name) => format!("gogo:{name}"),
            op => NAMES
                .iter()
                .find(|(_, o)| *o == op)
                .map(|(n, _)| (*n).to_string())
                .expect("every op has a name"),
        }
    }
}

/// The board's USB vendor and product.
const VENDOR: u16 = 0x0461;
const PRODUCT: u16 = 0x0020;

/// A report's length.
const REPORT: usize = 64;

/// How many sensors the board has.
const SENSORS: usize = 8;

/// `gogo:primitives`, as NetLogo 7.0.4 reports it.
const PRIMITIVES: [&str; 18] = [
    "primitives <this command, returns prims listing>",
    "----reading (inputs)---",
    "read-sensors {returns all 8 sensor values in a list}",
    "read-sensor <number> {number should be between 1 and 8 inclusive}",
    "----writing (outputs)---",
    "beep",
    "led <0 off 1 on> {refers to the user LED (yellow)",
    "talk-to-output-ports <List of output letter(s) to talk to> {e.g, [\"A\"] for port A, [\"A\" \"B\" \"D\" ] for ports A, B, and D}",
    "set-output-port-power <power value 0-100 for current output-port (see talk-to-output-ports)> {0 = full off; 100 = full on.  Sets board value to <power>% of 255.}",
    "output-port-on {turns current output-port (see talk-to-output-ports) on}",
    "output-port-off {turns current output-port (see talk-to-output-ports) off}",
    "output-port-clockwise {makes current output-port (see talk-to-output-ports) go clockwise}",
    "output-port-counterclockwise {makes current output-port (see talk-to-output-ports) go counterclockwise}",
    "set-servo <position> {makes current servo (see talk-to-output-ports) move to position <position> 0-255}",
    "----utility functions---",
    "read-all <returns entire byte sequence of HID device's status message> {converts to byte digits to hex strings}",
    "send-bytes <sends any byte sequence to the gogo> {list of integers will get padded out with zeroes.}",
    "howmany-gogos <returns number of HID gogos currently connected>",
];

/// How the board's reports are read: when asked, waiting up to 200 milliseconds (NetLogo's
/// `gogo` daemon), or all the time, the latest kept (its `gogo6` daemon).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reading {
    Asked,
    Always,
}

/// The system's USB HID devices, through `hidapi` where it has a backend: its own Rust on
/// Windows and Linux, the C library on macOS. Elsewhere there is never a board.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod hid {
    pub(super) type Device = hidapi::HidDevice;

    pub(super) fn open(vendor: u16, product: u16) -> Option<Device> {
        hidapi::HidApi::new().ok()?.open(vendor, product).ok()
    }

    pub(super) fn count(vendor: u16, product: u16) -> usize {
        hidapi::HidApi::new().map_or(0, |api| {
            api.device_list()
                .filter(|d| d.vendor_id() == vendor && d.product_id() == product)
                .count()
        })
    }

    pub(super) fn write(device: &Device, report: &[u8]) -> bool {
        device.write(report).is_ok()
    }

    /// Reads a report, waiting up to `ms` milliseconds: its length (0 when none came), or
    /// `None` when the device failed.
    pub(super) fn read(device: &Device, buf: &mut [u8], ms: i32) -> Option<usize> {
        device.read_timeout(buf, ms).ok()
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod hid {
    pub(super) enum Device {}

    pub(super) fn open(_: u16, _: u16) -> Option<Device> {
        None
    }

    pub(super) fn count(_: u16, _: u16) -> usize {
        0
    }

    pub(super) fn write(device: &Device, _: &[u8]) -> bool {
        match *device {}
    }

    pub(super) fn read(device: &Device, _: &mut [u8], _: i32) -> Option<usize> {
        match *device {}
    }
}

/// The board, open, and the thread reading it when it is read all the time.
struct Board {
    device: Arc<Mutex<hid::Device>>,
    latest: Option<Latest>,
}

/// The latest report, and the thread that reads them until told to stop.
struct Latest {
    report: Arc<Mutex<[u8; REPORT]>>,
    stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
}

impl Drop for Latest {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The extension's state in a model: whether it has started talking to the board (NetLogo's
/// daemon running), how, and the board when one is attached.
#[derive(Default)]
pub(crate) struct Gogo {
    reading: Option<Reading>,
    board: Option<Board>,
    /// When the board was last looked for, not found: it is looked for again after a second.
    looked: Option<Instant>,
    /// Whether the old version's message was given.
    warned: bool,
}

impl std::fmt::Debug for Gogo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gogo")
            .field("reading", &self.reading)
            .field("board", &self.board.is_some())
            .finish()
    }
}

impl Gogo {
    /// Starts talking to the board, reading as `reading` says; with a board to read always,
    /// whether one is attached.
    fn start(&mut self, reading: Reading) -> bool {
        self.reading = Some(reading);
        self.board = None;
        self.looked = None;
        self.attach();
        self.board.is_some()
    }

    /// Looks for the board if none is open and it wasn't looked for in the last second.
    fn attach(&mut self) {
        if self.board.is_some()
            || self
                .looked
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        let Some(device) = hid::open(VENDOR, PRODUCT) else {
            self.looked = Some(Instant::now());
            return;
        };
        let device = Arc::new(Mutex::new(device));
        let latest = (self.reading == Some(Reading::Always)).then(|| {
            let report = Arc::new(Mutex::new([0u8; REPORT]));
            let stop = Arc::new(AtomicBool::new(false));
            let reader = {
                let (device, report, stop) = (device.clone(), report.clone(), stop.clone());
                std::thread::spawn(move || {
                    let mut buf = [0u8; REPORT];
                    while !stop.load(Ordering::Relaxed) {
                        let read = hid::read(&lock(&device), &mut buf, 30);
                        match read {
                            Some(n) if n > 0 => *lock(&report) = buf,
                            Some(_) => {}
                            None => break,
                        }
                        std::thread::sleep(Duration::from_millis(30));
                    }
                })
            };
            Latest {
                report,
                stop,
                reader: Some(reader),
            }
        });
        self.board = Some(Board { device, latest });
    }

    /// Talking to the board, started the first time as NetLogo's `gogo` daemon starts.
    fn talking(&mut self) -> &mut Gogo {
        if self.reading.is_none() {
            self.start(Reading::Asked);
        }
        self.attach();
        self
    }

    /// Sends a report; without a board, nowhere. A board that fails is let go.
    fn send(&mut self, message: [u8; REPORT]) {
        let gogo = self.talking();
        if let Some(board) = &gogo.board {
            let mut report = [0u8; REPORT + 1];
            report[1..].copy_from_slice(&message);
            if !hid::write(&lock(&board.device), &report) {
                gogo.board = None;
            }
        }
    }

    /// The board's latest report; all 0 without a board.
    fn receive(&mut self) -> [u8; REPORT] {
        let gogo = self.talking();
        let Some(board) = &gogo.board else {
            return [0; REPORT];
        };
        if let Some(latest) = &board.latest {
            return *lock(&latest.report);
        }
        let mut buf = [0u8; REPORT];
        let read = hid::read(&lock(&board.device), &mut buf, 200);
        match read {
            Some(_) => buf,
            None => {
                gogo.board = None;
                [0; REPORT]
            }
        }
    }

    /// The sensors, read again once when a board says all are 0, as boards of a later kind send
    /// every other report empty.
    fn sensors(&mut self) -> [i16; SENSORS] {
        let read = |report: [u8; REPORT]| {
            std::array::from_fn(|i| i16::from_be_bytes([report[1 + 2 * i], report[2 + 2 * i]]))
        };
        let sensors: [i16; SENSORS] = read(self.receive());
        if self.board.is_some() && sensors.iter().all(|&s| s == 0) {
            return read(self.receive());
        }
        sensors
    }
}

/// How many boards are attached.
fn attached() -> usize {
    hid::count(VENDOR, PRODUCT)
}

/// A command report: its command, and the bytes after it.
fn message(command: u8, values: &[u8]) -> [u8; REPORT] {
    let mut m = [0u8; REPORT];
    m[1] = command;
    m[2..2 + values.len()].copy_from_slice(values);
    m
}

/// A number's whole part as Java's `intValue` takes it.
fn int_value(n: f64) -> i32 {
    n as i32
}

impl Machine<'_> {
    /// The ports named in a list, `"a"` to `"d"` by their first letter (any case), as a mask.
    fn port_mask(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<u8> {
        let items = self.list_arg(prim, args, 0, env)?;
        let mut mask = 0;
        for item in items.iter() {
            // The extension takes the first character of the item as text, which an empty
            // string hasn't.
            let text = crate::dump::dump(self.world, item, false);
            let first = text
                .chars()
                .next()
                .ok_or_else(|| failed("String index out of range: 0".to_string()))?;
            mask |= match first.to_ascii_lowercase() {
                'a' => 1,
                'b' => 2,
                'c' => 4,
                'd' => 8,
                _ => 0,
            };
        }
        Ok(mask)
    }

    /// An old version's primitive: says once, as NetLogo does, that the model needs the
    /// `gogo-serial` extension; in the app as a message, as NetLogo's window shows it.
    fn gogo_old(&mut self, name: &str) {
        let gogo = self.io.gogo.get_or_insert_default();
        if gogo.warned {
            return;
        }
        gogo.warned = true;
        let text = format!(
            "This model is using a primitive (gogo:{name}) from the old version of the GoGo \
             extension. Use gogo-serial for older GoGo boards."
        );
        match self.io.user_dialog.as_mut() {
            Some(dialog) => {
                (dialog.0)(UserRequest::Message(text));
            }
            None => self.io.print(&format!("{text}\n"), false),
        }
    }

    pub(super) fn exec_gogo(&mut self, op: GogoOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Gogo(op);
        let report = match op {
            GogoOp::Init => {
                let name = self.string_arg(prim, args, 0, env)?;
                let gogo = self.io.gogo.get_or_insert_default();
                // Every failure of NetLogo's `gogo:init` is the one message.
                let fail = || failed("Error in loading HID services");
                if gogo.reading.is_some() {
                    return Err(fail());
                }
                match &*name {
                    "gogo" => {
                        gogo.start(Reading::Asked);
                    }
                    // NetLogo's `gogo6` daemon ends at once without a board, and the next
                    // primitive starts the other.
                    "gogo6" => {
                        if !gogo.start(Reading::Always) {
                            gogo.reading = None;
                        }
                    }
                    _ => return Err(fail()),
                }
                return Ok(Flow::Next);
            }
            GogoOp::Beep => message(11, &[]),
            GogoOp::Led => {
                let on = int_value(self.number_arg(prim, args, 0, env)?) == 1;
                message(10, &[0, u8::from(on)])
            }
            GogoOp::TalkToOutputPorts => message(7, &[self.port_mask(prim, args, env)?]),
            GogoOp::TalkToServos => message(14, &[self.port_mask(prim, args, env)?]),
            GogoOp::SetOutputPortPower => {
                let power = int_value(self.number_arg(prim, args, 0, env)?);
                message(6, &[0, 0, power as u8])
            }
            GogoOp::SetServo => {
                let duty = int_value(self.number_arg(prim, args, 0, env)?);
                message(9, &[0, 0, duty as u8])
            }
            GogoOp::OutputPortOn => message(2, &[0, 1]),
            GogoOp::OutputPortOff => message(2, &[0, 0]),
            GogoOp::OutputPortClockwise => message(3, &[0, 1]),
            GogoOp::OutputPortCounterclockwise => message(3, &[0, 0]),
            // The first 64 numbers of the list, each a byte, the rest 0.
            GogoOp::SendBytes => {
                let items = self.list_arg(prim, args, 0, env)?;
                let mut m = [0u8; REPORT];
                for (byte, item) in m.iter_mut().zip(items.iter()) {
                    let Value::Number(n) = item else {
                        return Err(failed(format!(
                            "class {} cannot be cast to class java.lang.Double",
                            java_class(item)
                        )));
                    };
                    *byte = int_value(*n) as u8;
                }
                m
            }
            GogoOp::Old(name) => {
                self.gogo_old(name);
                return Ok(Flow::Next);
            }
            _ => unreachable!("{op:?} is a reporter"),
        };
        self.io.gogo.get_or_insert_default().send(report);
        Ok(Flow::Next)
    }

    pub(super) fn eval_gogo(&mut self, op: GogoOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Gogo(op);
        Ok(match op {
            GogoOp::Primitives => {
                Value::list(PRIMITIVES.iter().map(|s| Value::string(s)).collect())
            }
            GogoOp::ReadSensors => {
                let sensors = self.io.gogo.get_or_insert_default().sensors();
                Value::list(
                    sensors
                        .iter()
                        .map(|&s| Value::Number(f64::from(s)))
                        .collect(),
                )
            }
            GogoOp::ReadSensor => {
                let n = int_value(self.number_arg(prim, args, 0, env)?);
                if !(1..=SENSORS as i32).contains(&n) {
                    return Err(failed(format!(
                        "Sensor Number must be between 1 and 8 (inclusive).  You entered {n}"
                    )));
                }
                let sensors = self.io.gogo.get_or_insert_default().sensors();
                Value::Number(f64::from(sensors[n as usize - 1]))
            }
            GogoOp::ReadAll => {
                let report = self.io.gogo.get_or_insert_default().receive();
                Value::list(
                    report
                        .iter()
                        .map(|b| Value::string(&format!("{b:02X}")))
                        .collect(),
                )
            }
            GogoOp::HowmanyGogos => {
                self.io.gogo.get_or_insert_default().talking();
                Value::Number(attached() as f64)
            }
            GogoOp::Old(name) => {
                self.gogo_old(name);
                return Err(old_reporter(name));
            }
            _ => unreachable!("{op:?} is a command"),
        })
    }
}

/// What an old version's reporter reports: nothing, which NetLogo can't take as a value.
fn old_reporter(name: &str) -> crate::eval::Error {
    crate::eval::Error::runtime(format!(
        "GOGO:{} has no value: it is a primitive of the GoGo extension's old version",
        name.to_ascii_uppercase()
    ))
}

/// The Java class of a NetLogo value, as a cast's error names it.
fn java_class(value: &Value) -> &'static str {
    match value {
        Value::String(_) => "java.lang.String",
        Value::Boolean(_) => "java.lang.Boolean",
        Value::List(_) => "org.nlogo.core.LogoList",
        _ => "java.lang.Object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_as_the_board_takes_them() {
        assert_eq!(&message(11, &[])[..4], &[0, 11, 0, 0]);
        assert_eq!(&message(6, &[0, 0, 200])[..5], &[0, 6, 0, 0, 200]);
        assert_eq!(&message(7, &[5])[..3], &[0, 7, 5]);
    }

    #[test]
    fn without_a_board_reads_are_zero() {
        let mut gogo = Gogo::default();
        if attached() > 0 {
            return;
        }
        assert_eq!(gogo.sensors(), [0; SENSORS]);
        assert_eq!(gogo.receive(), [0; REPORT]);
        assert_eq!(gogo.reading, Some(Reading::Asked));
        gogo.send(message(11, &[]));
    }

    #[test]
    fn old_primitives_are_known() {
        assert_eq!(GogoOp::from_name("gogo:ports"), Some(GogoOp::Old("ports")));
        assert_eq!(GogoOp::from_name("gogo:beep"), Some(GogoOp::Beep));
        assert_eq!(GogoOp::Old("open?").name(), "gogo:open?");
        assert_eq!(GogoOp::from_name("gogo:nothing"), None);
    }
}
