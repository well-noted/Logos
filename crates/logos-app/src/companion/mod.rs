//! The mobile companion: a web
//! app for a phone on the same network. It shows the experiments running in Logos and the
//! approval cards waiting, and the models open on the desktop, whose Interface it can run.
//!
//! The local API accepts connections from this computer only. The companion is a separate
//! listener with far less in it, and the user turns it on:
//! - it is off when Logos starts, and stops when Logos exits;
//! - its port answers HTTPS and plain HTTP. HTTPS uses a certificate authority of Logos's own
//!   (`tls`), which the phone installs once. Plain HTTP serves only the first-visit
//!   page and that certificate, and refuses every call to the API;
//! - a phone pairs with a one-time code from the QR code in Settings, which expires after ten
//!   minutes, and gets a 256-bit token of its own; Logos keeps only the token's SHA-256 hash, and
//!   each paired phone can be revoked;
//! - each phone has a level the user sets (View, View and run, Edit). Its own actions are the
//!   user's, on the companion's channel, decided by the approval policy with the level's
//!   categories as the grant;
//! - it reaches only models already open on the desktop; it opens no files.

pub(crate) mod source;

mod tls;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use logos_api::connection::{new_token, same_token};
use logos_capabilities::policy::{self, Decision, Mode, Permissions};
use logos_capabilities::{Actor, Category, Channel, Session};
use logos_nlogox::WidgetValue;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use tls::{Addresses, Authority, Resolver};

/// The port used when the settings name none.
pub const DEFAULT_PORT: u16 = 47815;
/// How long a pairing code works.
const PAIRING_LIFE: Duration = Duration::from_secs(10 * 60);
/// The largest request accepted.
const MAX_BODY: usize = 64 * 1024;
/// Connections served at once; more are closed at once.
const MAX_CONNECTIONS: usize = 16;
/// Event streams one phone may hold open.
const MAX_STREAMS: usize = 3;
/// Events waiting for a slow phone before its stream is dropped (it reconnects and reads the
/// whole state again).
const STREAM_BACKLOG: usize = 512;
/// How often an idle event stream says it is still there.
const HEARTBEAT: Duration = Duration::from_secs(15);
/// Where the certificate authority's certificate is downloaded.
const CA_PATH: &str = "/logos-companion-ca.crt";
/// Live views one phone may hold open.
const MAX_VIEWS: usize = 2;
/// Frames a second a live view sends, unless the phone asks for another rate in this range.
const VIEW_FPS: u32 = 5;
const VIEW_FPS_RANGE: std::ops::RangeInclusive<u32> = 1..=15;
/// A larger view is scaled down to this many pixels on its longer side before it is sent.
const VIEW_MAX_SIDE: u32 = 1024;
const VIEW_QUALITY: u8 = 70;

/// The first-visit page, over plain HTTP: installs the certificate and moves to HTTPS.
const SETUP: &str = include_str!("companion.html");
/// The phone app, over HTTPS (app/src/mobile, built by `npm run build`).
const APP: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="referrer" content="no-referrer">
<meta name="color-scheme" content="light dark">
<meta name="theme-color" content="#1d1f24">
<meta name="mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-title" content="Logos">
<title>Logos</title>
<link rel="manifest" href="manifest.webmanifest">
<link rel="icon" href="icon.png">
<link rel="apple-touch-icon" href="icon-square.png">
<link rel="stylesheet" href="mobile.css">
</head>
<body>
<div id="app"></div>
<script type="module" src="mobile.js"></script>
</body>
</html>
"##;
const APP_JS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../app/dist/mobile/mobile.js"
));
const APP_CSS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../app/dist/mobile/mobile.css"
));
/// What the phone's browser reads to add the app to the home screen, with its own icon and
/// without the browser's address bar.
const MANIFEST: &str = r##"{
  "name": "Logos",
  "short_name": "Logos",
  "start_url": "/",
  "scope": "/",
  "display": "standalone",
  "background_color": "#1d1f24",
  "theme_color": "#1d1f24",
  "icons": [
    { "src": "icon.png", "sizes": "256x256", "type": "image/png", "purpose": "any" },
    { "src": "icon-square.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable" }
  ]
}
"##;
const ICON: &[u8] = include_bytes!("../../icons/icon.png");
/// The same mark without rounded corners, for home screens that apply their own shape.
const ICON_SQUARE: &[u8] = include_bytes!("../../icons/icon-square.png");

/// The first-visit page runs its own inline script; the phone app only its bundle.
const CSP_SETUP: &str = "default-src 'none'; script-src 'unsafe-inline'; \
     style-src 'unsafe-inline'; connect-src 'self' https:; img-src 'self' data:; \
     frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
const CSP_APP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
     connect-src 'self'; img-src 'self' data: blob:; manifest-src 'self'; \
     frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// What a phone may do, set by the user in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// Read everything the phone shows; reject approval cards.
    #[default]
    View,
    /// Also run the model (buttons, step, stop), change its settings, and approve cards that
    /// don't edit.
    Run,
    /// Also approve cards that edit.
    Edit,
}

impl Level {
    /// The categories the phone's own actions may have. Spending and network access are never
    /// among them.
    pub fn categories(self) -> Vec<Category> {
        match self {
            Level::View => vec![Category::Read],
            Level::Run => vec![Category::Read, Category::Run, Category::Experiment],
            Level::Edit => vec![
                Category::Read,
                Category::Run,
                Category::Experiment,
                Category::Edit,
            ],
        }
    }

    /// Whether a phone at this level may approve a card: one that edits, or lets a client
    /// connect to the local API, needs Edit; any other needs View and run.
    pub fn may_approve(self, kind: &str, categories: &[Category]) -> bool {
        if kind == "connect" || categories.contains(&Category::Edit) {
            self == Level::Edit
        } else {
            self != Level::View
        }
    }
}

/// The policy session a phone's own actions are decided in: the user, on the companion's
/// channel, granted its level's categories and nothing else.
fn phone_session(level: Level) -> Session {
    Session {
        id: 0,
        actor: Actor::User,
        channel: Channel::Companion,
        root: None,
        model: None,
        permissions: Permissions {
            granted: Some(level.categories()),
            ..Permissions::default()
        },
        conversation: None,
        local_provider: false,
    }
}

/// A paired phone, as kept in the settings: the hash of its token, never the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub token_hash: String,
    /// Milliseconds since 1970-01-01 UTC.
    pub paired_ms: u64,
    /// A stored phone with no level starts at View.
    #[serde(default)]
    pub level: Level,
}

/// Something a phone does to an open model.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum Action {
    /// Presses a button: a once-button runs, a forever button starts or stops.
    Press { index: usize },
    /// Runs the first forever button once.
    Step,
    /// Stops the forever run.
    Stop,
    /// Sets a slider, switch, chooser or input box.
    Set { index: usize, value: WidgetValue },
    /// Sets the speed slider, 0 to 100 (50 is NetLogo's normal speed).
    Speed { value: u64 },
}

/// What the app shows and does for the companion.
pub trait Source: Send + Sync {
    /// Experiments and approval cards, as the page's JSON.
    fn state(&self) -> Value;
    /// A waiting card's kind and categories, to check that the phone may approve it.
    fn card(&self, card: u64) -> Option<(String, Vec<Category>)>;
    /// Answers an approval card; `device` is the phone's name, for the activity log.
    fn answer(&self, card: u64, approve: bool, device: &str) -> Result<(), String>;
    /// The paired phones changed (paired, forgotten, a new level); the app saves them.
    fn devices_changed(&self, devices: &[Device]);
    /// The models open on the desktop, each with its `id`.
    fn models(&self) -> Value;
    /// Whether the user turned Remote control on for an open model. Phones see no other model:
    /// not in the list, not its data, not its events, and can't run it.
    fn shared(&self, id: u64) -> bool;
    /// An open model as the phone shows it: widgets, Info, the run, monitors and plots.
    fn model(&self, id: u64) -> Result<Value, String>;
    /// Does what the phone asked to an open model; `device` is for the activity log.
    fn act(&self, id: u64, action: &Action, device: &str) -> Result<(), String>;
    /// Sends a shared model's view once more, when it isn't running, so a live view that
    /// starts has a frame to show.
    fn redraw(&self, id: u64);
    /// The model's assistant chats, most recent first.
    fn chats(&self, id: u64) -> Result<Value, String>;
    /// A chat as the phone shows it, or the most recent one; without its provider messages.
    fn chat(&self, id: u64, session: Option<&str>) -> Result<Value, String>;
    /// A new chat's id; nothing is stored until its first message.
    fn new_chat(&self, id: u64) -> Result<String, String>;
    /// What a chat lets the assistant do without asking: its mode and Run freely.
    fn chat_mode(&self, id: u64, session: &str) -> Result<(Mode, bool), String>;
    /// Starts a turn in a chat with the user's message, from `device`, and returns at once;
    /// the reply comes as `assistant-live` events and the turn's end as `companion-chat`.
    fn chat_send(&self, id: u64, session: &str, text: &str, device: &str) -> Result<(), String>;
    /// Stops the turn running in a chat: whether one was.
    fn chat_stop(&self, session: &str) -> bool;
    /// The model's code as the phone shows it: the code, its outline, and the
    /// language server's diagnostics for it, null when it hasn't checked this code.
    fn code(&self, id: u64) -> Result<Value, String>;
    /// NetLogo's names by class, for highlighting.
    fn language(&self) -> Result<Value, String>;
    /// A chart of the model's Flowchart: the diagram, the model's charts, the chart edits
    /// waiting, the diagram with them made, and whether the flow is being watched. `chart` here
    /// and below names one of the model's charts, its main chart when `None`.
    fn flow(&self, id: u64, chart: Option<&str>) -> Result<Value, String>;
    /// Approves and dismisses waiting chart edits, from `device`.
    fn flow_decide(
        &self,
        id: u64,
        chart: Option<&str>,
        approve: &[u64],
        dismiss: &[u64],
        device: &str,
    ) -> Result<Value, String>;
    /// Starts or stops watching the model's flow through a chart, from `device`; the reporters
    /// its blocks show are made from the diagram, not sent by the phone.
    fn flow_watch(
        &self,
        id: u64,
        chart: Option<&str>,
        on: bool,
        device: &str,
    ) -> Result<(), String>;
    /// Moves blocks of a chart to (x, y), from `device`, as one step in the desktop's chart
    /// Undo history.
    fn flow_move(
        &self,
        id: u64,
        chart: Option<&str>,
        moves: &[BlockMove],
        device: &str,
    ) -> Result<(), String>;
}

/// A block of a Flowchart moved on a phone.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BlockMove {
    pub id: String,
    pub x: f64,
    pub y: f64,
}

/// The most blocks a phone moves in one call, and the farthest from the origin it puts one.
const MAX_MOVES: usize = 50;
const MAX_COORDINATE: f64 = 100_000.0;
/// The longest chart name a phone sends, in bytes (a chart's name is at most 60 characters).
const MAX_CHART_NAME: usize = 240;

/// Whether a chart name from a phone is one to look for: one line and not too long. Logos
/// finds it among the model's charts, so it never makes a path.
fn chart_ok(chart: Option<&str>) -> bool {
    chart.is_none_or(|c| c.len() <= MAX_CHART_NAME && !c.chars().any(char::is_control))
}

/// The most chart edits a phone decides on in one call.
const MAX_CHART_EDITS: usize = 1000;

/// The longest message a phone sends to the assistant, in characters.
const MAX_CHAT_TEXT: usize = 20_000;

/// Whether `s` can be a chat's id (`assistant::new_session_id`): it names a file, so nothing
/// else is passed on.
fn chat_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The categories a message to a chat needs from the phone's level: Run, since the assistant
/// works on the model; Edit as well where the chat lets it edit without asking.
fn chat_needs(mode: Mode) -> Vec<Category> {
    match mode {
        Mode::AskBeforeRunningOrSpending => vec![Category::Run, Category::Edit],
        _ => vec![Category::Run],
    }
}

const NOT_SHARED: &str = "This model isn't shared with phones. Turn on Remote control for it in \
     Logos, next to the model's tabs.";

/// The app's events a phone follows (`ipc.ts` names them), passed on to its event streams.
const EVENTS: &[&str] = &[
    "model-run",
    "model-ticks",
    "model-monitors",
    "model-plots",
    "model-output",
    "model-widgets",
    "model-error",
    "model-applied",
    "model-speed",
    // The assistant's replies as they come, and the end of a turn a phone started.
    "assistant-live",
    "companion-chat",
    "approval-request",
    "approval-done",
    // A model's Remote control switch changed: the phone reads the list again.
    "companion-models",
    // Watching the flow: the steps running and the blocks' values; the watch ending.
    "flow-step",
    "flow-values",
    "flow-watch",
    // A model's chart edits waiting, or its chart edited (the phone reads the chart again).
    "flow-proposals",
    "flow-chart-edited",
];

/// Events that name their model `id`: a phone gets only which model, so a chart's text (in
/// `flow-chart-edited`) stays on the computer.
const MODEL_ONLY: &[&str] = &["flow-proposals", "flow-chart-edited"];

/// An event as a stream sends it, with the model it is about, if any.
type Message = (Option<u64>, Arc<str>);

struct Subscriber {
    id: u64,
    device: String,
    tx: SyncSender<Message>,
}

/// A phone's live view of a model.
struct Watcher {
    id: u64,
    device: String,
}

/// A model's latest message of one kind, and how many of that kind came before.
type Latest = (u64, Arc<[u8]>);

/// The kinds of the view stream's messages a live view passes on: rendered frames
/// (`session::encode_view`) and overlay samples (`overlay::encode`).
const PICTURE: u8 = 1;
const OVERLAYS: u8 = 3;

/// Passes the app's events to the phones' event streams. Made before the app's core, so the
/// app's `emit` can publish to it.
#[derive(Default)]
pub struct Hub {
    subscribers: Mutex<Vec<Subscriber>>,
    next: AtomicU64,
    watchers: Mutex<Vec<Watcher>>,
    /// Each model's latest view frame and overlay sample, by model and kind, kept only while a
    /// phone has the app open.
    views: Mutex<HashMap<(u64, u8), Latest>>,
    view_changed: Condvar,
}

impl Hub {
    /// Passes an event on, when phones follow it. A stream whose phone falls behind is closed;
    /// the phone reconnects and reads everything again.
    pub fn publish(&self, name: &str, payload: &Value) {
        if !EVENTS.contains(&name) {
            return;
        }
        let mut subs = self.subscribers.lock().unwrap();
        if subs.is_empty() {
            return;
        }
        let (model, text): (_, Arc<str>) = if MODEL_ONLY.contains(&name) {
            let model = payload.get("id").and_then(Value::as_u64);
            let payload = json!({ "model": model });
            (model, format!("event: {name}\ndata: {payload}\n\n").into())
        } else {
            let model = payload.get("model").and_then(Value::as_u64);
            (model, format!("event: {name}\ndata: {payload}\n\n").into())
        };
        subs.retain(|s| s.tx.try_send((model, text.clone())).is_ok());
    }

    fn subscribe(&self, device: &str) -> Option<(u64, Receiver<Message>)> {
        let mut subs = self.subscribers.lock().unwrap();
        if subs.iter().filter(|s| s.device == device).count() >= MAX_STREAMS {
            return None;
        }
        let (tx, rx) = sync_channel(STREAM_BACKLOG);
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        subs.push(Subscriber {
            id,
            device: device.to_owned(),
            tx,
        });
        Some((id, rx))
    }

    fn unsubscribe(&self, id: u64) {
        self.subscribers.lock().unwrap().retain(|s| s.id != id);
        self.forget_if_unwatched();
    }

    /// Ends a phone's streams (it was removed).
    fn drop_device(&self, device: &str) {
        self.subscribers
            .lock()
            .unwrap()
            .retain(|s| s.device != device);
        self.watchers.lock().unwrap().retain(|w| w.device != device);
        self.forget_if_unwatched();
    }

    fn clear(&self) {
        self.subscribers.lock().unwrap().clear();
        self.watchers.lock().unwrap().clear();
        self.forget_if_unwatched();
    }

    fn phones_open(&self) -> bool {
        !self.subscribers.lock().unwrap().is_empty() || !self.watchers.lock().unwrap().is_empty()
    }

    /// Keeps a model's latest rendered view frame and overlay sample for the phones' live
    /// views, while a phone has the app open; agent state isn't kept.
    pub fn offer_frame(&self, model: u64, frame: &[u8]) {
        let Some(&kind) = frame.first().filter(|k| [PICTURE, OVERLAYS].contains(k)) else {
            return;
        };
        if !self.phones_open() {
            return;
        }
        let mut views = self.views.lock().unwrap();
        let count = views.get(&(model, kind)).map_or(0, |(n, _)| *n) + 1;
        views.insert((model, kind), (count, Arc::from(frame)));
        self.view_changed.notify_all();
    }

    /// Drops a model's frames (it was closed).
    pub fn forget_view(&self, model: u64) {
        self.views.lock().unwrap().retain(|(m, _), _| *m != model);
    }

    fn forget_if_unwatched(&self) {
        if !self.phones_open() {
            self.views.lock().unwrap().clear();
        }
        self.view_changed.notify_all();
    }

    fn watch(&self, device: &str) -> Option<u64> {
        let mut w = self.watchers.lock().unwrap();
        if w.iter().filter(|x| x.device == device).count() >= MAX_VIEWS {
            return None;
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        w.push(Watcher {
            id,
            device: device.to_owned(),
        });
        Some(id)
    }

    fn unwatch(&self, id: u64) {
        self.watchers.lock().unwrap().retain(|w| w.id != id);
        self.forget_if_unwatched();
    }

    fn watching(&self, id: u64) -> bool {
        self.watchers.lock().unwrap().iter().any(|w| w.id == id)
    }

    /// The model's messages newer than those `seen` (by kind, as `[PICTURE, OVERLAYS]`), waiting
    /// up to `wait` for one.
    fn next_view(&self, model: u64, seen: [u64; 2], wait: Duration) -> Vec<(u8, Latest)> {
        let kinds = [PICTURE, OVERLAYS];
        let newer = |v: &HashMap<(u64, u8), Latest>| -> Vec<(u8, Latest)> {
            kinds
                .iter()
                .zip(seen)
                .filter_map(|(&k, n)| {
                    v.get(&(model, k))
                        .filter(|(c, _)| *c > n)
                        .map(|l| (k, l.clone()))
                })
                .collect()
        };
        let views = self.views.lock().unwrap();
        let (views, _) = self
            .view_changed
            .wait_timeout_while(views, wait, |v| newer(v).is_empty())
            .unwrap();
        newer(&views)
    }
}

/// A message of a live view: the length of the rest (u32, little-endian), then the rest, whose
/// first byte is its kind. A rendered frame (kind 1) is sent as kind (u8), padding to 8, ticks
/// (f64, NaN before `reset-ticks`), width and height (u32), then the picture as JPEG; an overlay
/// sample (kind 3) as the view stream has it (`overlay::encode`). A length of zero says the
/// stream is still there.
fn view_message(kind: u8, frame: &[u8]) -> Option<Vec<u8>> {
    if kind == OVERLAYS {
        let mut out = Vec::with_capacity(4 + frame.len());
        out.extend_from_slice(&(frame.len() as u32).to_le_bytes());
        out.extend_from_slice(frame);
        return Some(out);
    }
    let word = |at: usize| Some(u32::from_le_bytes(frame.get(at..at + 4)?.try_into().ok()?));
    let ticks = frame.get(16..24)?;
    let (w, h) = (word(32)?, word(36)?);
    if w == 0 || h == 0 {
        return None;
    }
    let rgba = frame.get(40..40 + (w as usize) * (h as usize) * 4)?;
    // Every `step`th pixel, so the longer side fits.
    let step = w.max(h).div_ceil(VIEW_MAX_SIDE);
    let (ow, oh) = (w.div_ceil(step), h.div_ceil(step));
    let mut rgb = Vec::with_capacity((ow * oh * 3) as usize);
    for y in (0..h).step_by(step as usize) {
        for x in (0..w).step_by(step as usize) {
            let at = ((y * w + x) * 4) as usize;
            rgb.extend_from_slice(&rgba[at..at + 3]);
        }
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, VIEW_QUALITY)
        .encode(&rgb, ow, oh, image::ExtendedColorType::Rgb8)
        .ok()?;
    let mut out = Vec::with_capacity(28 + jpeg.len());
    out.extend_from_slice(&((24 + jpeg.len()) as u32).to_le_bytes());
    out.extend_from_slice(&[PICTURE, 0, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(ticks);
    out.extend_from_slice(&ow.to_le_bytes());
    out.extend_from_slice(&oh.to_le_bytes());
    out.extend_from_slice(&jpeg);
    Some(out)
}

/// A pairing code and when it stops working.
struct Pairing {
    code: String,
    expires: Instant,
    expires_ms: u64,
}

struct Running {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
}

pub struct Companion {
    source: Arc<dyn Source>,
    hub: Arc<Hub>,
    devices: Mutex<Vec<Device>>,
    /// When each phone last read the state, in this session.
    seen: Mutex<HashMap<String, u64>>,
    pairing: Mutex<Option<Pairing>>,
    running: Mutex<Option<Running>>,
    /// Where the certificate authority is kept (the app data folder).
    dir: PathBuf,
    /// The addresses the server certificate names.
    addresses: Addresses,
    /// Loaded or made when the companion first starts.
    authority: Mutex<Option<Arc<Authority>>>,
    tls: Mutex<Option<Arc<rustls::ServerConfig>>>,
}

/// The companion's state for the Settings section.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub running: bool,
    pub port: Option<u16>,
    /// The first-visit address with the pairing code, for the QR code; while a code is valid.
    pub pair_url: Option<String>,
    pub pair_qr: Option<String>,
    pub pair_expires_ms: Option<u64>,
    /// The phone app's HTTPS address, for a phone already paired.
    pub url: Option<String>,
    /// The first-visit address without a code, where a phone installs the certificate.
    pub setup_url: Option<String>,
    /// The certificate authority's SHA-256 fingerprint, once it exists.
    pub ca_fingerprint: Option<String>,
    pub devices: Vec<DeviceView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub paired_ms: u64,
    pub last_seen_ms: Option<u64>,
    pub level: Level,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn hash(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The address other machines on the network reach this one at: the address of the
/// interface the default route uses. Connecting a UDP socket sends nothing.
pub fn lan_address() -> Option<IpAddr> {
    let s = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    s.connect(("192.0.2.1", 9)).ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// The addresses the server certificate names: the network address and this computer's own.
pub fn addresses() -> Vec<IpAddr> {
    let mut out: Vec<IpAddr> = lan_address().into_iter().collect();
    out.push(IpAddr::from([127, 0, 0, 1]));
    out
}

/// A reply: a whole body, or the phone's event stream.
enum Reply {
    Body {
        code: u16,
        kind: &'static str,
        body: Vec<u8>,
        csp: &'static str,
    },
    Events(Device),
    /// A live view of a model, at frames a second.
    View(Device, u64, u32),
}

fn json_reply(code: u16, v: Value) -> Reply {
    Reply::Body {
        code,
        kind: "application/json",
        body: v.to_string().into_bytes(),
        csp: CSP_APP,
    }
}

fn fail(code: u16, message: &str) -> Reply {
    json_reply(code, json!({ "error": message }))
}

fn page(kind: &'static str, body: impl Into<Vec<u8>>, csp: &'static str) -> Reply {
    Reply::Body {
        code: 200,
        kind,
        body: body.into(),
        csp,
    }
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        _ => "Error",
    }
}

fn head(code: u16, kind: &str, length: Option<usize>, csp: &str) -> String {
    let length = length
        .map(|n| format!("Content-Length: {n}\r\n"))
        .unwrap_or_default();
    format!(
        "HTTP/1.1 {code} {}\r\nContent-Type: {kind}\r\n{length}Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         X-Frame-Options: DENY\r\nContent-Security-Policy: {csp}\r\nConnection: close\r\n\r\n",
        reason(code)
    )
}

impl Companion {
    pub fn new(
        source: Arc<dyn Source>,
        devices: Vec<Device>,
        hub: Arc<Hub>,
        dir: PathBuf,
        addresses: Addresses,
    ) -> Arc<Companion> {
        Arc::new(Companion {
            source,
            hub,
            devices: Mutex::new(devices),
            seen: Mutex::default(),
            pairing: Mutex::new(None),
            running: Mutex::new(None),
            dir,
            addresses,
            authority: Mutex::new(None),
            tls: Mutex::new(None),
        })
    }

    /// The certificate authority, loaded or made the first time.
    fn authority(&self) -> std::io::Result<Arc<Authority>> {
        let mut a = self.authority.lock().unwrap();
        if let Some(a) = a.as_ref() {
            return Ok(a.clone());
        }
        let made = Arc::new(Authority::load_or_make(&self.dir)?);
        *a = Some(made.clone());
        Ok(made)
    }

    /// Starts listening on `port` of every interface (`127.0.0.1` in tests), with a new
    /// pairing code.
    pub fn start(self: &Arc<Self>, host: &str, port: u16) -> std::io::Result<()> {
        self.stop();
        let resolver = Resolver::new(self.authority()?, self.addresses)?;
        *self.tls.lock().unwrap() = Some(tls::server_config(resolver)?);
        let listener = TcpListener::bind((host, port))?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let me = self.clone();
        let stopping = stop.clone();
        let open = Arc::new(AtomicUsize::new(0));
        std::thread::Builder::new()
            .name("logos-companion".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if stopping.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    if open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                        open.fetch_sub(1, Ordering::SeqCst);
                        let _ = stream.shutdown(Shutdown::Both);
                        continue;
                    }
                    let me = me.clone();
                    let done = open.clone();
                    let spawned = std::thread::Builder::new()
                        .name("logos-companion-request".into())
                        .spawn(move || {
                            me.serve(stream);
                            done.fetch_sub(1, Ordering::SeqCst);
                        });
                    if spawned.is_err() {
                        open.fetch_sub(1, Ordering::SeqCst);
                    }
                }
            })?;
        *self.running.lock().unwrap() = Some(Running { addr, stop });
        self.new_pairing();
        Ok(())
    }

    pub fn stop(&self) {
        if let Some(r) = self.running.lock().unwrap().take() {
            r.stop.store(true, Ordering::Relaxed);
            // Wakes the accept loop so it sees the flag.
            let wake = if r.addr.ip().is_unspecified() {
                SocketAddr::from(([127, 0, 0, 1], r.addr.port()))
            } else {
                r.addr
            };
            let _ = TcpStream::connect_timeout(&wake, Duration::from_millis(200));
        }
        *self.pairing.lock().unwrap() = None;
        self.hub.clear();
    }

    /// Where the app's events and view frames reach the phones.
    pub fn hub(&self) -> Arc<Hub> {
        self.hub.clone()
    }

    pub fn port(&self) -> Option<u16> {
        self.running.lock().unwrap().as_ref().map(|r| r.addr.port())
    }

    /// A new pairing code, replacing the last one.
    pub fn new_pairing(&self) {
        *self.pairing.lock().unwrap() = Some(Pairing {
            code: new_token(),
            expires: Instant::now() + PAIRING_LIFE,
            expires_ms: now_ms() + PAIRING_LIFE.as_millis() as u64,
        });
    }

    fn save_devices(&self, change: impl FnOnce(&mut Vec<Device>)) {
        let devices = {
            let mut d = self.devices.lock().unwrap();
            change(&mut d);
            d.clone()
        };
        self.source.devices_changed(&devices);
    }

    pub fn revoke(&self, id: &str) {
        self.save_devices(|d| d.retain(|x| x.id != id));
        self.hub.drop_device(id);
    }

    pub fn set_level(&self, id: &str, level: Level) {
        self.save_devices(|d| {
            if let Some(x) = d.iter_mut().find(|x| x.id == id) {
                x.level = level;
            }
        });
    }

    pub fn status(&self, host: Option<IpAddr>) -> Status {
        let port = self.port();
        let h = host
            .map(|h| h.to_string())
            .unwrap_or_else(|| "localhost".into());
        let setup = port.map(|p| format!("http://{h}:{p}/"));
        let pairing = self.pairing.lock().unwrap();
        let valid = pairing
            .as_ref()
            .filter(|p| p.expires > Instant::now() && port.is_some());
        let pair_url = valid
            .zip(setup.as_ref())
            .map(|(p, b)| format!("{b}#{}", p.code));
        let pair_qr = pair_url.as_deref().and_then(|u| {
            let code = qrcode::QrCode::new(u.as_bytes()).ok()?;
            Some(
                code.render::<qrcode::render::svg::Color>()
                    .min_dimensions(200, 200)
                    .quiet_zone(true)
                    .build(),
            )
        });
        let seen = self.seen.lock().unwrap();
        Status {
            running: port.is_some(),
            port,
            pair_expires_ms: valid.map(|p| p.expires_ms),
            pair_url,
            pair_qr,
            url: port.map(|p| format!("https://{h}:{p}/")),
            setup_url: setup,
            ca_fingerprint: self
                .authority
                .lock()
                .unwrap()
                .as_ref()
                .map(|a| a.fingerprint()),
            devices: self
                .devices
                .lock()
                .unwrap()
                .iter()
                .map(|d| DeviceView {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    paired_ms: d.paired_ms,
                    last_seen_ms: seen.get(&d.id).copied(),
                    level: d.level,
                })
                .collect(),
        }
    }

    /// The paired phone a request's `Authorization: Bearer` token belongs to.
    fn device_of(&self, token: Option<&str>) -> Option<Device> {
        let h = hash(token?);
        self.devices
            .lock()
            .unwrap()
            .iter()
            .find(|d| same_token(&d.token_hash, &h))
            .cloned()
    }

    fn is_paired(&self, id: &str) -> bool {
        self.devices.lock().unwrap().iter().any(|d| d.id == id)
    }

    fn pair(&self, code: &str, name: &str) -> Result<Value, (u16, String)> {
        {
            let mut p = self.pairing.lock().unwrap();
            let ok = p
                .as_ref()
                .is_some_and(|p| p.expires > Instant::now() && same_token(&p.code, code));
            if !ok {
                return Err((
                    403,
                    "This pairing code has expired or was already used. Show a new one in \
                     Logos: Settings, Mobile companion."
                        .into(),
                ));
            }
            // A code pairs one phone.
            *p = None;
        }
        let token = new_token();
        let name: String = name.trim().chars().take(60).collect();
        let device = Device {
            id: new_token()[..12].to_owned(),
            name: if name.is_empty() {
                "Phone".into()
            } else {
                name
            },
            token_hash: hash(&token),
            paired_ms: now_ms(),
            level: Level::View,
        };
        let reply = json!({ "token": token, "id": device.id, "name": device.name });
        self.save_devices(|d| d.push(device));
        Ok(reply)
    }

    fn route(&self, req: &Request, secure: bool) -> Reply {
        match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/") if secure => page("text/html; charset=utf-8", APP, CSP_APP),
            ("GET", "/") => page("text/html; charset=utf-8", SETUP, CSP_SETUP),
            ("GET", "/mobile.js") if secure => page("text/javascript", APP_JS, CSP_APP),
            ("GET", "/mobile.css") if secure => page("text/css", APP_CSS, CSP_APP),
            ("GET", "/manifest.webmanifest") if secure => {
                page("application/manifest+json", MANIFEST, CSP_APP)
            }
            ("GET", "/icon.png") if secure => page("image/png", ICON, CSP_APP),
            ("GET", "/icon-square.png") if secure => page("image/png", ICON_SQUARE, CSP_APP),
            ("GET", CA_PATH) => match self.authority() {
                Ok(a) => page("application/x-x509-ca-cert", a.der(), CSP_APP),
                Err(_) => fail(404, "Not found."),
            },
            (_, p) if p.starts_with("/api/") && !secure => fail(
                403,
                "Logos answers this only over HTTPS. Open the companion's https:// address.",
            ),
            ("GET", "/api/ping") => json_reply(200, json!({})),
            ("POST", "/api/pair") => {
                #[derive(Deserialize)]
                struct Pair {
                    code: String,
                    #[serde(default)]
                    name: String,
                }
                match serde_json::from_slice::<Pair>(&req.body) {
                    Ok(p) => match self.pair(&p.code, &p.name) {
                        Ok(v) => json_reply(200, v),
                        Err((c, m)) => fail(c, &m),
                    },
                    Err(_) => fail(400, "The request isn't valid."),
                }
            }
            (
                _,
                "/api/state" | "/api/answer" | "/api/forget" | "/api/events" | "/api/models"
                | "/api/model" | "/api/act" | "/api/view" | "/api/chats" | "/api/chat"
                | "/api/chat/send" | "/api/chat/stop" | "/api/code" | "/api/language" | "/api/flow"
                | "/api/flow/decide" | "/api/flow/watch" | "/api/flow/move",
            ) => self.paired_call(req),
            _ => fail(404, "Not found."),
        }
    }

    /// A call from a paired phone: its token, then its level, then the call.
    fn paired_call(&self, req: &Request) -> Reply {
        let Some(device) = self.device_of(req.bearer.as_deref()) else {
            return fail(
                401,
                "This phone isn't paired with Logos, or was removed. Pair it again from \
                 Logos: Settings, Mobile companion.",
            );
        };
        self.seen
            .lock()
            .unwrap()
            .insert(device.id.clone(), now_ms());
        let needs: &[Category] = match req.path.as_str() {
            "/api/act" | "/api/chat/send" | "/api/chat/stop" | "/api/flow/watch" => {
                &[Category::Run]
            }
            // Moving blocks writes the chart's file.
            "/api/flow/move" => &[Category::Edit],
            // Forgetting itself is always allowed; answering a card is checked by the card.
            "/api/forget" | "/api/answer" => &[],
            _ => &[Category::Read],
        };
        if !needs.is_empty()
            && policy::decide(&phone_session(device.level), needs) != Decision::Allow
        {
            if needs.contains(&Category::Edit) {
                return fail(
                    403,
                    "This needs Edit. Choose Edit for this phone in Logos: Settings, Mobile \
                     companion.",
                );
            }
            return fail(
                403,
                "This phone may only view. To run models from it, choose View and run for it \
                 in Logos: Settings, Mobile companion.",
            );
        }
        match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/api/state") => {
                let mut v = self.source.state();
                v["device"] = json!(device.name);
                v["level"] = json!(device.level);
                json_reply(200, v)
            }
            ("POST", "/api/answer") => {
                #[derive(Deserialize)]
                struct Answer {
                    card: u64,
                    approve: bool,
                }
                let Ok(a) = serde_json::from_slice::<Answer>(&req.body) else {
                    return fail(400, "The request isn't valid.");
                };
                if a.approve {
                    match self.source.card(a.card) {
                        None => return fail(409, "That request has already ended."),
                        Some((kind, cats)) if !device.level.may_approve(&kind, &cats) => {
                            return fail(
                                403,
                                "This phone can't approve this request. Approve it in Logos, \
                                 or give the phone more in Settings, Mobile companion.",
                            );
                        }
                        Some(_) => {}
                    }
                }
                match self.source.answer(a.card, a.approve, &device.name) {
                    Ok(()) => json_reply(200, json!({})),
                    Err(m) => fail(409, &m),
                }
            }
            ("POST", "/api/forget") => {
                self.revoke(&device.id);
                json_reply(200, json!({}))
            }
            ("GET", "/api/events") => Reply::Events(device),
            ("GET", "/api/models") => {
                let mut models = self.source.models();
                if let Some(list) = models.as_array_mut() {
                    list.retain(|m| m["id"].as_u64().is_some_and(|id| self.source.shared(id)));
                }
                json_reply(200, models)
            }
            ("GET", "/api/model") => {
                let Some(id) = query_number(&req.query, "id") else {
                    return fail(400, "The request isn't valid.");
                };
                if !self.source.shared(id) {
                    return fail(404, NOT_SHARED);
                }
                match self.source.model(id) {
                    Ok(v) => json_reply(200, v),
                    Err(m) => fail(404, &m),
                }
            }
            ("GET", "/api/chats") => {
                let Some(id) = query_number(&req.query, "id") else {
                    return fail(400, "The request isn't valid.");
                };
                if !self.source.shared(id) {
                    return fail(404, NOT_SHARED);
                }
                match self.source.chats(id) {
                    Ok(v) => json_reply(200, v),
                    Err(m) => fail(404, &m),
                }
            }
            ("GET", "/api/chat") => {
                let Some(id) = query_number(&req.query, "id") else {
                    return fail(400, "The request isn't valid.");
                };
                let session = req
                    .query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("session="));
                if session.is_some_and(|s| !chat_id(s)) {
                    return fail(400, "The request isn't valid.");
                }
                if !self.source.shared(id) {
                    return fail(404, NOT_SHARED);
                }
                match self.source.chat(id, session) {
                    Ok(v) => json_reply(200, v),
                    Err(m) => fail(404, &m),
                }
            }
            ("POST", "/api/chat/send") => {
                #[derive(Deserialize)]
                struct Send {
                    id: u64,
                    /// The chat; none for a new one.
                    session: Option<String>,
                    text: String,
                }
                let Ok(m) = serde_json::from_slice::<Send>(&req.body) else {
                    return fail(400, "The request isn't valid.");
                };
                if m.session.as_deref().is_some_and(|s| !chat_id(s))
                    || m.text.trim().is_empty()
                    || m.text.chars().count() > MAX_CHAT_TEXT
                {
                    return fail(400, "The message is empty or too long.");
                }
                if !self.source.shared(m.id) {
                    return fail(403, NOT_SHARED);
                }
                let session = match m.session {
                    Some(s) => s,
                    None => match self.source.new_chat(m.id) {
                        Ok(s) => s,
                        Err(e) => return fail(409, &e),
                    },
                };
                let mode = match self.source.chat_mode(m.id, &session) {
                    Ok((mode, _)) => mode,
                    Err(e) => return fail(409, &e),
                };
                if policy::decide(&phone_session(device.level), &chat_needs(mode))
                    != Decision::Allow
                {
                    return fail(
                        403,
                        "This chat lets the assistant edit without asking, so only a phone at \
                         Edit may send to it. Choose Edit for this phone in Logos (Settings, \
                         Mobile companion), or change the chat's mode in Logos.",
                    );
                }
                match self.source.chat_send(m.id, &session, &m.text, &device.name) {
                    Ok(()) => json_reply(200, json!({ "session": session })),
                    Err(e) => fail(409, &e),
                }
            }
            ("POST", "/api/chat/stop") => {
                #[derive(Deserialize)]
                struct Stop {
                    id: u64,
                    session: String,
                }
                match serde_json::from_slice::<Stop>(&req.body) {
                    Ok(s) if !chat_id(&s.session) => fail(400, "The request isn't valid."),
                    Ok(s) if !self.source.shared(s.id) => fail(403, NOT_SHARED),
                    Ok(s) => {
                        json_reply(200, json!({ "stopped": self.source.chat_stop(&s.session) }))
                    }
                    Err(_) => fail(400, "The request isn't valid."),
                }
            }
            ("GET", "/api/code") => {
                let Some(id) = query_number(&req.query, "id") else {
                    return fail(400, "The request isn't valid.");
                };
                if !self.source.shared(id) {
                    return fail(404, NOT_SHARED);
                }
                match self.source.code(id) {
                    Ok(v) => json_reply(200, v),
                    Err(m) => fail(404, &m),
                }
            }
            ("GET", "/api/language") => match self.source.language() {
                Ok(v) => json_reply(200, v),
                Err(m) => fail(503, &m),
            },
            ("GET", "/api/flow") => {
                let chart = query_text(&req.query, "chart");
                let Some(id) = query_number(&req.query, "id") else {
                    return fail(400, "The request isn't valid.");
                };
                if !chart_ok(chart.as_deref()) {
                    return fail(400, "The request isn't valid.");
                }
                if !self.source.shared(id) {
                    return fail(404, NOT_SHARED);
                }
                match self.source.flow(id, chart.as_deref()) {
                    Ok(v) => json_reply(200, v),
                    Err(m) => fail(404, &m),
                }
            }
            ("POST", "/api/flow/decide") => {
                #[derive(Deserialize)]
                struct Decide {
                    id: u64,
                    #[serde(default)]
                    chart: Option<String>,
                    #[serde(default)]
                    approve: Vec<u64>,
                    #[serde(default)]
                    dismiss: Vec<u64>,
                }
                let Ok(d) = serde_json::from_slice::<Decide>(&req.body) else {
                    return fail(400, "The request isn't valid.");
                };
                if d.approve.len() > MAX_CHART_EDITS
                    || d.dismiss.len() > MAX_CHART_EDITS
                    || !chart_ok(d.chart.as_deref())
                {
                    return fail(400, "The request isn't valid.");
                }
                if !self.source.shared(d.id) {
                    return fail(403, NOT_SHARED);
                }
                // Dismissing is turning a card down, which every level may; approving edits
                // the chart.
                if !d.approve.is_empty()
                    && policy::decide(&phone_session(device.level), &[Category::Edit])
                        != Decision::Allow
                {
                    return fail(
                        403,
                        "Approving chart edits needs Edit. Approve them in Logos, or choose \
                         Edit for this phone in Settings, Mobile companion.",
                    );
                }
                match self.source.flow_decide(
                    d.id,
                    d.chart.as_deref(),
                    &d.approve,
                    &d.dismiss,
                    &device.name,
                ) {
                    Ok(v) => json_reply(200, v),
                    Err(m) => fail(409, &m),
                }
            }
            ("POST", "/api/flow/move") => {
                #[derive(Deserialize)]
                struct Move {
                    id: u64,
                    #[serde(default)]
                    chart: Option<String>,
                    blocks: Vec<BlockMove>,
                }
                let Ok(m) = serde_json::from_slice::<Move>(&req.body) else {
                    return fail(400, "The request isn't valid.");
                };
                let fits = |v: f64| v.is_finite() && v.abs() <= MAX_COORDINATE;
                if m.blocks.is_empty()
                    || m.blocks.len() > MAX_MOVES
                    || !chart_ok(m.chart.as_deref())
                    || m.blocks
                        .iter()
                        .any(|b| b.id.is_empty() || b.id.len() > 300 || !fits(b.x) || !fits(b.y))
                {
                    return fail(400, "The request isn't valid.");
                }
                if !self.source.shared(m.id) {
                    return fail(403, NOT_SHARED);
                }
                match self
                    .source
                    .flow_move(m.id, m.chart.as_deref(), &m.blocks, &device.name)
                {
                    Ok(()) => json_reply(200, json!({})),
                    Err(e) => fail(409, &e),
                }
            }
            ("POST", "/api/flow/watch") => {
                #[derive(Deserialize)]
                struct Watch {
                    id: u64,
                    #[serde(default)]
                    chart: Option<String>,
                    on: bool,
                }
                match serde_json::from_slice::<Watch>(&req.body) {
                    Ok(w) if !chart_ok(w.chart.as_deref()) => fail(400, "The request isn't valid."),
                    Ok(w) if !self.source.shared(w.id) => fail(403, NOT_SHARED),
                    Ok(w) => {
                        match self
                            .source
                            .flow_watch(w.id, w.chart.as_deref(), w.on, &device.name)
                        {
                            Ok(()) => json_reply(200, json!({})),
                            Err(m) => fail(409, &m),
                        }
                    }
                    Err(_) => fail(400, "The request isn't valid."),
                }
            }
            ("GET", "/api/view") => {
                let Some(id) = query_number(&req.query, "id") else {
                    return fail(400, "The request isn't valid.");
                };
                if !self.source.shared(id) {
                    return fail(404, NOT_SHARED);
                }
                let (low, high) = (*VIEW_FPS_RANGE.start(), *VIEW_FPS_RANGE.end());
                let fps = query_number(&req.query, "fps")
                    .map_or(VIEW_FPS, |f| (f.min(u64::from(high)) as u32).max(low));
                Reply::View(device, id, fps)
            }
            ("POST", "/api/act") => {
                #[derive(Deserialize)]
                struct Act {
                    id: u64,
                    #[serde(flatten)]
                    action: Action,
                }
                match serde_json::from_slice::<Act>(&req.body) {
                    Ok(a) if !self.source.shared(a.id) => fail(403, NOT_SHARED),
                    Ok(a) => match self.source.act(a.id, &a.action, &device.name) {
                        Ok(()) => json_reply(200, json!({})),
                        Err(m) => fail(409, &m),
                    },
                    Err(_) => fail(400, "The request isn't valid."),
                }
            }
            _ => fail(405, "Not allowed."),
        }
    }

    fn serve(&self, tcp: TcpStream) {
        let _ = tcp.set_read_timeout(Some(Duration::from_secs(10)));
        let _ = tcp.set_write_timeout(Some(Duration::from_secs(10)));
        // A TLS connection starts with a handshake record (0x16); anything else is plain HTTP.
        let mut first = [0u8; 1];
        let tls = matches!(tcp.peek(&mut first), Ok(1) if first[0] == 0x16);
        if tls {
            let Some(config) = self.tls.lock().unwrap().clone() else {
                return;
            };
            let Ok(conn) = rustls::ServerConnection::new(config) else {
                return;
            };
            let mut s = rustls::StreamOwned::new(conn, tcp);
            self.exchange(&mut s, true);
            s.conn.send_close_notify();
            let _ = s.flush();
            let _ = s.sock.shutdown(Shutdown::Both);
        } else {
            let mut s = tcp;
            self.exchange(&mut s, false);
            let _ = s.flush();
            let _ = s.shutdown(Shutdown::Both);
        }
    }

    /// Reads one request and writes its reply.
    fn exchange<S: Read + Write>(&self, s: &mut S, secure: bool) {
        let reply = match read_request(s) {
            Ok(req) => self.route(&req, secure),
            Err(code) => Reply::Body {
                code,
                kind: "text/plain",
                body: Vec::new(),
                csp: CSP_APP,
            },
        };
        match reply {
            Reply::Body {
                code,
                kind,
                body,
                csp,
            } => {
                let _ = s.write_all(head(code, kind, Some(body.len()), csp).as_bytes());
                let _ = s.write_all(&body);
            }
            Reply::Events(device) => self.events(s, &device),
            Reply::View(device, model, fps) => self.view(s, &device, model, fps),
        }
    }

    /// A phone's event stream (server-sent events): the app's events in `EVENTS`, until the
    /// phone goes, is removed, or the companion stops.
    fn events<S: Read + Write>(&self, s: &mut S, device: &Device) {
        let Some((sub, rx)) = self.hub.subscribe(&device.id) else {
            let body =
                json!({ "error": "This phone has too many event streams open." }).to_string();
            let _ =
                s.write_all(head(429, "application/json", Some(body.len()), CSP_APP).as_bytes());
            let _ = s.write_all(body.as_bytes());
            return;
        };
        let start = format!(
            "{}: connected\n\n",
            head(200, "text/event-stream", None, CSP_APP)
        );
        let mut ok = s
            .write_all(start.as_bytes())
            .and_then(|_| s.flush())
            .is_ok();
        while ok {
            let message: Arc<str> = match rx.recv_timeout(HEARTBEAT) {
                // An event about a model the user hasn't shared isn't sent.
                Ok((Some(model), _)) if !self.source.shared(model) => continue,
                Ok((_, m)) => m,
                Err(RecvTimeoutError::Timeout) => ": ping\n\n".into(),
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if !self.is_paired(&device.id) {
                break;
            }
            ok = s
                .write_all(message.as_bytes())
                .and_then(|_| s.flush())
                .is_ok();
        }
        self.hub.unsubscribe(sub);
    }

    /// A phone's live view of a shared model: its rendered frames as JPEG and its overlay
    /// samples, at most `fps` a second, the latest each time, so a slow phone gets fewer frames
    /// rather than late ones. It ends when the phone goes, is removed, the model stops being shared, or the
    /// companion stops.
    fn view<S: Read + Write>(&self, s: &mut S, device: &Device, model: u64, fps: u32) {
        let Some(watch) = self.hub.watch(&device.id) else {
            let body = json!({ "error": "This phone has too many live views open." }).to_string();
            let _ =
                s.write_all(head(429, "application/json", Some(body.len()), CSP_APP).as_bytes());
            let _ = s.write_all(body.as_bytes());
            return;
        };
        let mut ok = s
            .write_all(head(200, "application/octet-stream", None, CSP_APP).as_bytes())
            .and_then(|_| s.flush())
            .is_ok();
        self.source.redraw(model);
        let gap = Duration::from_secs(1) / fps;
        let mut seen = [0, 0];
        let mut sent: Option<Instant> = None;
        let mut spoke = Instant::now();
        while ok
            && self.hub.watching(watch)
            && self.is_paired(&device.id)
            && self.source.shared(model)
        {
            if let Some(wait) = sent.map(|t| gap.saturating_sub(t.elapsed()))
                && !wait.is_zero()
            {
                std::thread::sleep(wait);
            }
            let fresh = self.hub.next_view(model, seen, Duration::from_secs(1));
            let mut message = Vec::new();
            for (kind, (n, frame)) in fresh {
                seen[usize::from(kind == OVERLAYS)] = n;
                message.extend(view_message(kind, &frame).unwrap_or_default());
            }
            if !message.is_empty() {
                sent = Some(Instant::now());
            } else if spoke.elapsed() >= HEARTBEAT {
                message = vec![0; 4];
            } else {
                continue;
            }
            spoke = Instant::now();
            ok = s.write_all(&message).and_then(|_| s.flush()).is_ok();
        }
        self.hub.unwatch(watch);
    }
}

/// A whole number from the request's query, such as `id` in `?id=3`.
fn query_number(query: &str, key: &str) -> Option<u64> {
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
        .and_then(|v| v.parse().ok())
}

/// Text from the request's query with its `%XX` escapes decoded, such as `chart` in
/// `?chart=Fish%20market`.
fn query_text(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
        .map(crate::editors::infomedia::percent_decoded)
}

struct Request {
    method: String,
    /// Without the query.
    path: String,
    query: String,
    bearer: Option<String>,
    body: Vec<u8>,
}

/// Reads one HTTP/1.1 request, or the status code to refuse it with.
fn read_request<S: Read>(stream: &mut S) -> Result<Request, u16> {
    let mut r = BufReader::new(stream.take((MAX_BODY + 16 * 1024) as u64));
    let mut line = String::new();
    r.read_line(&mut line).map_err(|_| 400u16)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().ok_or(400u16)?.to_owned();
    let target = parts.next().ok_or(400u16)?;
    let target = target.split('#').next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let (path, query) = (path.to_owned(), query.to_owned());
    let mut length = 0usize;
    let mut bearer = None;
    loop {
        line.clear();
        if r.read_line(&mut line).map_err(|_| 400u16)? == 0 {
            return Err(400);
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        let Some((k, v)) = l.split_once(':') else {
            return Err(400);
        };
        let v = v.trim();
        if k.eq_ignore_ascii_case("content-length") {
            length = v.parse().map_err(|_| 400u16)?;
        } else if k.eq_ignore_ascii_case("authorization") {
            bearer = v
                .strip_prefix("Bearer ")
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty());
        }
    }
    if length > MAX_BODY {
        return Err(413);
    }
    let mut body = vec![0; length];
    r.read_exact(&mut body).map_err(|_| 400u16)?;
    Ok(Request {
        method,
        path,
        query,
        bearer,
        body,
    })
}

#[cfg(test)]
mod tests;
