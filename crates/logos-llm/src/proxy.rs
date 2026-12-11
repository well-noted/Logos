//! The recording proxy: a server on `127.0.0.1` that the model's language
//! model clients are pointed at. It forwards each call to the provider and records it with the
//! run in progress, or, in replay, answers it from the recording.
//!
//! Clients reach it in two ways: through the base-URL variables of the hosted
//! providers' libraries, with a path prefix per provider (`/anthropic`, `/openai/v1`,
//! `/google`), and as the HTTP proxy for plain-HTTP addresses such as a local Ollama, where the
//! request names the whole URL. One proxy serves one NetLogo process, which runs one run
//! at a time while recording, so every call belongs to the run the caller last began.

use std::collections::BTreeMap;
use std::io::{BufReader, Read};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use serde::Serialize;
use serde_json::{Value, json};

use crate::TAG_HEADER;
use crate::http::{self, Request};
use crate::provider::{classify, extract};
use crate::record::{CallRecord, Chunk, Provider};
use crate::redact::{self, Secrets};

/// Where calls go when they reach the proxy through a base URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upstreams {
    pub anthropic: String,
    pub openai: String,
    pub google: String,
    /// Jev (TypeSafe AI).
    pub typesafe: String,
    /// The Microsoft Foundry endpoint for Microsoft-Decision-1; no default.
    pub microsoft: String,
}

impl Default for Upstreams {
    fn default() -> Self {
        Upstreams {
            anthropic: "https://api.anthropic.com".into(),
            openai: "https://api.openai.com/v1".into(),
            google: "https://generativelanguage.googleapis.com".into(),
            typesafe: "https://api.typesafe.ai".into(),
            microsoft: String::new(),
        }
    }
}

impl Upstreams {
    /// The providers' own addresses, or the base URLs already set for the run (in `env`, then
    /// in this process's environment), which the proxy then stands in front of.
    pub fn from_env(env: &[(String, String)]) -> Upstreams {
        let get = |name: &str| {
            env.iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
                .or_else(|| std::env::var(name).ok())
                .filter(|v| !v.trim().is_empty())
                .map(|v| v.trim_end_matches('/').to_owned())
        };
        let d = Upstreams::default();
        Upstreams {
            anthropic: get("ANTHROPIC_BASE_URL").unwrap_or(d.anthropic),
            openai: get("OPENAI_BASE_URL").unwrap_or(d.openai),
            google: get("GOOGLE_GEMINI_BASE_URL").unwrap_or(d.google),
            typesafe: get("TYPESAFE_BASE_URL").unwrap_or(d.typesafe),
            microsoft: get("MICROSOFT_FOUNDRY_ENDPOINT").unwrap_or(d.microsoft),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Forward every call and record it.
    Record,
    /// Answer every call from the recording; nothing reaches a provider.
    Replay,
}

/// What a call needs from outside the proxy: budgets, the cache and a live call log
/// The defaults allow everything and cache nothing.
pub trait Hooks: Send + Sync {
    /// Before a call goes to the provider: may wait (calls per minute) or refuse it.
    fn before_forward(&self, _provider: Provider) -> Result<(), String> {
        Ok(())
    }
    /// An earlier answer to an identical request, when caching is on.
    fn cached(&self, _method: &str, _path: &str, _request: &Value) -> Option<CallRecord> {
        None
    }
    /// After every language model call, recorded, replayed or cached.
    fn after_call(&self, _call: &CallRecord) {}
}

struct NoHooks;
impl Hooks for NoHooks {}

pub struct Options {
    pub mode: Mode,
    pub upstreams: Upstreams,
    /// Values to keep out of recordings.
    pub secrets: Secrets,
    pub hooks: Option<Arc<dyn Hooks>>,
    /// Where real keys come from for calls that carry placeholders.
    pub keys: Option<Arc<dyn KeySource>>,
}

/// What NetLogo and Python get instead of a key in the app: `logos-key:NAME`. The proxy
/// replaces it with the key's value in calls to that key's provider only.
pub const KEY_PLACEHOLDER: &str = "logos-key:";

/// The environment that gives a process placeholders for `names`.
pub fn placeholder_env(names: &[String]) -> Vec<(String, String)> {
    names
        .iter()
        .map(|n| (n.clone(), format!("{KEY_PLACEHOLDER}{n}")))
        .collect()
}

/// Real keys for placeholders.
pub trait KeySource: Send + Sync {
    /// The value of key `name` for a call going to `upstream` (scheme and host), or `None`
    /// when that key may not go there or has no value.
    fn key(&self, name: &str, upstream: &str) -> Option<String>;
}

/// A replayed request that differs from the recording at its position.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mismatch {
    pub run: u64,
    pub seq: u64,
    /// The recorded request, or `None` when the run made more calls than were recorded.
    pub expected: Option<Value>,
    /// The request the run made, or `None` when it made fewer calls than were recorded.
    pub got: Option<Value>,
}

impl std::fmt::Display for Mismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (&self.expected, &self.got) {
            (Some(e), Some(g)) => write!(
                f,
                "run {} call {} doesn't match the recording.\nRecorded: {}\nNow:      {}",
                self.run, self.seq, e, g
            ),
            (None, Some(g)) => write!(
                f,
                "run {} made call {}, beyond the {} recorded: {}",
                self.run,
                self.seq,
                self.seq - 1,
                g
            ),
            (Some(_), None) => write!(
                f,
                "run {} made {} calls; the recording has more",
                self.run,
                self.seq - 1
            ),
            (None, None) => write!(f, "run {} differs from the recording", self.run),
        }
    }
}

/// The calls of one run.
#[derive(Debug, Clone, Default)]
pub struct RunCalls {
    pub run: u64,
    pub calls: Vec<CallRecord>,
    pub mismatch: Option<Mismatch>,
    /// Calls that took a place in the run but whose handler ended before they were recorded
    /// (a bug, not a model's behavior): each says which and why. A recording with any is
    /// incomplete, and the caller must fail the run rather than keep it.
    pub lost: Vec<String>,
    /// Calls the model's client gave up on before any answer reached it (a timeout of its own,
    /// a crash): not part of the recording, and not numbered in it. See [`Abandoned`].
    pub abandoned: Vec<Abandoned>,
}

/// A request whose client closed its connection before it heard anything back, so the model
/// never saw an answer to it. It is left out of the recording and the numbering: a client that
/// timed out and asked again made, as far as the model can tell, only the second call, and a
/// replay (which answers at once and never times out) makes only that one too. Kept here, and
/// in the recording's `abandoned-calls.jsonl`, so the lost wait is visible.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Abandoned {
    pub run: u64,
    /// The number the request was given when it arrived, before the recording was numbered
    /// without it.
    pub arrival_seq: u64,
    /// Local time with offset, RFC 3339.
    pub started: String,
    /// How long the client waited, in milliseconds.
    pub waited_ms: f64,
    pub method: String,
    pub path: String,
    pub request: Value,
    pub agent: Option<String>,
    pub step: Option<String>,
}

#[derive(Default)]
struct Current {
    run: u64,
    /// Changes whenever a run begins or ends: a handler that outlives its run (it was still
    /// waiting on a provider when the run ended) must not touch the next one's state.
    epoch: u64,
    next_seq: u64,
    calls: Vec<CallRecord>,
    replay: Option<Vec<CallRecord>>,
    /// In replay, which recorded calls have answered a request.
    answered: Vec<bool>,
    mismatch: Option<Mismatch>,
    /// Calls of this run that have a number but are not yet stored or abandoned.
    pending: std::collections::BTreeSet<u64>,
    /// Calls that never got a record: see [`RunCalls::lost`].
    lost: Vec<String>,
    abandoned: Vec<Abandoned>,
}

/// How long a call that arrived out of order waits, in replay, for the call recorded at its
/// position to arrive too. Calls made together arrive within moments of each other; a call
/// that differs from its recording never does, and the replay then stops there.
const REORDER_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// What answers a request in replay.
enum Pick {
    /// The recorded call that answers it, and, for a call that came out of order, which recording it
    /// took and the position
    /// whose call must also arrive (within [`REORDER_WAIT`]) before it is answered.
    Answer(CallRecord, Option<(usize, usize)>),
    /// None does: the call recorded at its position (if any), and why when the request was
    /// recorded but can't be told apart from another.
    Mismatch(Option<CallRecord>, Option<String>),
}

/// When a recorded call was made: from its start for as long as it took, in milliseconds.
fn span(c: &CallRecord) -> Option<(f64, f64)> {
    let start = chrono::DateTime::parse_from_rfc3339(&c.started).ok()?;
    let ms = start.timestamp_millis() as f64;
    Some((ms, ms + c.elapsed_ms))
}

/// Whether two recorded calls were in flight at the same time. Without times to compare, they
/// may have been.
fn overlapped(a: &CallRecord, b: &CallRecord) -> bool {
    match (span(a), span(b)) {
        (Some((a0, a1)), Some((b0, b1))) => a0 <= b1 && b0 <= a1,
        _ => true,
    }
}

impl Current {
    /// The recorded call that answers the request arriving `seq`th: the one at its position
    /// when that is the same request, else the earliest not yet answered that is. Calls a
    /// model makes together (NetLogo's LLM extension's `llm:chat-all`, the Python bridge's
    /// threads) reach the proxy in any order, and each is answered by its own request; one that
    /// came out of order is answered once the call recorded at its position has arrived too
    /// (the caller waits for it), so a call that differs from its recording still stops the
    /// replay at its position.
    ///
    /// The same request recorded more than once with different answers can't always be told
    /// apart. Asked in turn (one agent asking twice, the native engine), the calls arrive in
    /// their recorded order and are answered by position. When the recorded calls were in
    /// flight together, or one arrives out of order, which caller got which answer depends on
    /// timing, so the replay stops and names the calls instead of choosing.
    fn pick(&mut self, seq: u64, method: &str, path: &str, request: &Value) -> Pick {
        let Some(rec) = &self.replay else {
            return Pick::Mismatch(None, None);
        };
        let at = seq as usize - 1;
        let same = |i: usize| !self.answered[i] && rec[i].same_request(method, path, request);
        let answer = |i: usize| (rec[i].status, &rec[i].response, &rec[i].stream);
        let in_order = at < rec.len() && same(at);
        let chosen = if in_order {
            Some(at)
        } else if at < rec.len() {
            (0..rec.len()).find(|&i| same(i))
        } else {
            None
        };
        let Some(i) = chosen else {
            return Pick::Mismatch(rec.get(at).cloned(), None);
        };
        let rival = (0..rec.len()).find(|&j| {
            j != i
                && same(j)
                && answer(j) != answer(i)
                && (!in_order || overlapped(&rec[i], &rec[j]))
        });
        if let Some(j) = rival {
            let (a, b) = (rec[i].seq.min(rec[j].seq), rec[i].seq.max(rec[j].seq));
            let when = if in_order {
                "were in flight at the same time"
            } else {
                "this one came out of order"
            };
            return Pick::Mismatch(
                rec.get(at).cloned(),
                Some(format!(
                    "recorded calls {a} and {b} are the same request with different answers, and {when}, so which caller got which answer can't be known"
                )),
            );
        }
        self.answered[i] = true;
        Pick::Answer(rec[i].clone(), (!in_order).then_some((i, at)))
    }
}

struct Shared {
    /// This proxy's own port: a request in proxy form addressed to it is one of its own
    /// base-URL requests, sent through `HTTP_PROXY`.
    port: u16,
    mode: Mode,
    upstreams: Upstreams,
    secrets: Secrets,
    hooks: Arc<dyn Hooks>,
    keys: Option<Arc<dyn KeySource>>,
    current: Mutex<Current>,
    /// Signalled when a call in flight is stored.
    settled: Condvar,
    /// Whether calls are kept for `end_run`; off when the hooks store each call themselves.
    collect: AtomicBool,
    stop: AtomicBool,
    /// HTTPS providers, through the environment's proxy if one is set.
    https: ureq::Agent,
    /// Plain-HTTP addresses (a local or LAN Ollama), always direct.
    direct: ureq::Agent,
}

pub struct Proxy {
    addr: SocketAddr,
    shared: Arc<Shared>,
    accept: Option<JoinHandle<()>>,
}

fn agent(proxy_from_env: bool) -> ureq::Agent {
    let mut b = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(None);
    if !proxy_from_env {
        b = b.proxy(None);
    }
    b.build().into()
}

impl Proxy {
    pub fn start(options: Options) -> std::io::Result<Proxy> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            port: addr.port(),
            mode: options.mode,
            upstreams: options.upstreams,
            secrets: options.secrets,
            hooks: options.hooks.unwrap_or_else(|| Arc::new(NoHooks)),
            keys: options.keys,
            current: Mutex::new(Current {
                next_seq: 1,
                ..Current::default()
            }),
            settled: Condvar::new(),
            collect: AtomicBool::new(true),
            stop: AtomicBool::new(false),
            https: agent(true),
            direct: agent(false),
        });
        let s = shared.clone();
        let accept = std::thread::Builder::new()
            .name("logos-llm-proxy".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if s.stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let s = s.clone();
                    let _ = std::thread::Builder::new()
                        .name("logos-llm-call".into())
                        .spawn(move || serve(&s, stream));
                }
            })?;
        Ok(Proxy {
            addr,
            shared,
            accept: Some(accept),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// The environment for the NetLogo process whose calls this proxy records. In replay, `HTTPS_PROXY` points here too, and the proxy refuses to tunnel, so
    /// an HTTPS call that bypasses the base URLs fails instead of reaching a provider.
    pub fn env(&self) -> Vec<(String, String)> {
        let u = self.url();
        let mut env = vec![
            ("ANTHROPIC_BASE_URL".to_owned(), format!("{u}/anthropic")),
            ("OPENAI_BASE_URL".to_owned(), format!("{u}/openai/v1")),
            ("GOOGLE_GEMINI_BASE_URL".to_owned(), format!("{u}/google")),
            ("HTTP_PROXY".to_owned(), u.clone()),
            ("http_proxy".to_owned(), u.clone()),
            ("NO_PROXY".to_owned(), String::new()),
            ("no_proxy".to_owned(), String::new()),
            // Turns on `logos_tag`.
            ("LOGOS_LLM_PROXY".to_owned(), u.clone()),
        ];
        if self.shared.mode == Mode::Replay {
            env.push(("HTTPS_PROXY".to_owned(), u.clone()));
            env.push(("https_proxy".to_owned(), u));
        }
        env
    }

    /// The environment for a run that only counts tokens: the base URLs and the tag
    /// helper's address, not `HTTP_PROXY`, so the model's other traffic (downloads, say) goes
    /// where it always went. A client that reaches a plain-HTTP server only through
    /// `HTTP_PROXY` isn't counted; the Logos LLM bridge and the providers' libraries are.
    pub fn count_env(&self) -> Vec<(String, String)> {
        let u = self.url();
        vec![
            ("ANTHROPIC_BASE_URL".to_owned(), format!("{u}/anthropic")),
            ("OPENAI_BASE_URL".to_owned(), format!("{u}/openai/v1")),
            ("GOOGLE_GEMINI_BASE_URL".to_owned(), format!("{u}/google")),
            ("LOGOS_LLM_PROXY".to_owned(), u),
        ]
    }

    /// Starts collecting the calls of `run`; in replay, `recorded` are the calls to answer
    /// from, in order.
    pub fn begin_run(&self, run: u64, recorded: Option<Vec<CallRecord>>) {
        let mut c = self.shared.current.lock().unwrap();
        let epoch = c.epoch + 1;
        let answered = vec![false; recorded.as_ref().map_or(0, Vec::len)];
        *c = Current {
            run,
            epoch,
            next_seq: 1,
            replay: recorded,
            answered,
            ..Current::default()
        };
    }

    /// The calls since `begin_run`, in order; collecting goes back to "outside any run".
    /// In replay, a run that made fewer calls than recorded is a mismatch.
    pub fn end_run(&self) -> RunCalls {
        let c = self.shared.current.lock().unwrap();
        // A client has its answer a moment before the proxy stores the call.
        let (mut c, _) = self
            .shared
            .settled
            .wait_timeout_while(c, std::time::Duration::from_secs(30), |c| {
                !c.pending.is_empty()
            })
            .unwrap();
        let mut done = std::mem::take(&mut *c);
        c.epoch = done.epoch + 1;
        c.next_seq = 1;
        drop(c);
        // A call still waiting for its answer when the run ends can't be recorded: say so,
        // rather than leave a gap to be found later.
        for seq in &done.pending {
            done.lost.push(format!(
                "language model call {seq} of run {} was still waiting for the model's answer when the run ended",
                done.run
            ));
        }
        done.calls.sort_by_key(|r| r.seq);
        // Number the recording without the calls nobody heard an answer to, so that it runs
        // 1, 2, 3 ... with no hole, and a replay (which asks for each call it makes in turn)
        // lines up with it.
        if !done.abandoned.is_empty() {
            let mut gone: Vec<u64> = done.abandoned.iter().map(|a| a.arrival_seq).collect();
            gone.sort_unstable();
            for c in &mut done.calls {
                c.seq -= gone.partition_point(|&g| g < c.seq) as u64;
            }
        }
        if done.mismatch.is_none()
            && let Some(rec) = &done.replay
            && let Some(left) = done.answered.iter().position(|a| !a)
        {
            done.mismatch = Some(Mismatch {
                run: done.run,
                seq: done.next_seq,
                expected: Some(request_of(&rec[left])),
                got: None,
            });
        }
        RunCalls {
            run: done.run,
            calls: done.calls,
            mismatch: done.mismatch,
            lost: done.lost,
            abandoned: done.abandoned,
        }
    }

    /// Stops keeping calls for `end_run`, for a caller whose hooks store each call as it
    /// happens (the app's interactive runs), so a long session doesn't hold them all.
    pub fn store_through_hooks_only(&self) {
        self.shared.collect.store(false, Ordering::Relaxed);
    }

    /// Whether the run in progress has departed from its recording.
    pub fn mismatched(&self) -> bool {
        self.shared.current.lock().unwrap().mismatch.is_some()
    }

    pub fn stop(&mut self) {
        if self.shared.stop.swap(true, Ordering::Relaxed) {
            return;
        }
        let _ = TcpStream::connect(self.addr);
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.stop();
    }
}

fn request_of(c: &CallRecord) -> Value {
    json!({ "method": c.method, "path": c.path, "body": c.request })
}

fn serve(s: &Shared, stream: TcpStream) {
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    let mut writer = stream;
    while let Ok(Some(req)) = http::read_request(&mut reader) {
        if s.stop.load(Ordering::Relaxed) || handle(s, &req, &mut writer).is_err() {
            break;
        }
        if req
            .header("connection")
            .is_some_and(|c| c.eq_ignore_ascii_case("close"))
        {
            break;
        }
    }
}

/// Error bodies in a shape every provider's client can at least print.
fn error_body(message: &str) -> Vec<u8> {
    json!({ "type": "error", "error": { "type": "logos_proxy", "message": message } })
        .to_string()
        .into_bytes()
}

/// Where a request goes: the provider's base and the path to append.
fn route(s: &Shared, target: &str) -> Option<(String, String)> {
    let mut target = target;
    if let Some(rest) = target.strip_prefix("http://") {
        // A client using Logos as its HTTP proxy names the whole URL.
        let (host, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let own = [
            format!("127.0.0.1:{}", s.port),
            format!("localhost:{}", s.port),
        ];
        if !own.iter().any(|o| o.eq_ignore_ascii_case(host)) {
            return Some((format!("http://{host}"), path.to_owned()));
        }
        // Addressed to the proxy itself: route it by its path, as if sent directly.
        target = path;
    }
    // Any address, through the proxy: /forward/https/host/path (the LLM bridge's own
    // addresses while recording).
    if let Some(rest) = target.strip_prefix("/forward/") {
        let (scheme, rest) = rest.split_once('/')?;
        if scheme != "http" && scheme != "https" {
            return None;
        }
        let (host, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        return (!host.is_empty()).then(|| (format!("{scheme}://{host}"), path.to_owned()));
    }
    let prefixes = [
        ("/anthropic", &s.upstreams.anthropic),
        ("/openai/v1", &s.upstreams.openai),
        ("/google", &s.upstreams.google),
        ("/typesafe", &s.upstreams.typesafe),
        ("/microsoft", &s.upstreams.microsoft),
    ];
    for (prefix, base) in prefixes {
        if let Some(rest) = target.strip_prefix(prefix)
            && (rest.is_empty() || rest.starts_with('/') || rest.starts_with('?'))
        {
            if base.is_empty() {
                return None;
            }
            return Some((base.clone(), rest.to_owned()));
        }
    }
    None
}

/// `agent=3; step=12`.
fn tag(req: &Request) -> (Option<String>, Option<String>) {
    let mut agent = None;
    let mut step = None;
    if let Some(t) = req.header(TAG_HEADER) {
        for part in t.split(';') {
            if let Some((k, v)) = part.split_once('=') {
                match k.trim() {
                    "agent" => agent = Some(v.trim().to_owned()),
                    "step" => step = Some(v.trim().to_owned()),
                    _ => {}
                }
            }
        }
    }
    (agent, step)
}

fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false)
}

fn handle(s: &Shared, req: &Request, w: &mut TcpStream) -> std::io::Result<()> {
    if req.method.eq_ignore_ascii_case("CONNECT") {
        return http::respond(
            w,
            403,
            "application/json",
            &error_body(
                "Logos's recording proxy doesn't pass HTTPS through; set the provider's base URL instead",
            ),
        );
    }
    let Some((base, path)) = route(s, &req.target) else {
        return http::respond(
            w,
            404,
            "application/json",
            &error_body(&format!(
                "Logos's recording proxy doesn't know {}",
                req.target
            )),
        );
    };
    let Some(provider) = classify(&path) else {
        // Not a language model call: forwarded unrecorded, in replay too.
        return forward(s, req, &base, &path, w, None)
            .client_error
            .map_or(Ok(()), |e| {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, e))
            });
    };
    let started = now();
    let t0 = Instant::now();
    let mut request: Value = serde_json::from_slice(&req.body)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&req.body).into_owned()));
    let provider = crate::provider::refine(provider, &path, &base, &request);
    s.secrets.scrub_json(&mut request);
    let stored_path = s.secrets.scrub(&redact::path(&path));
    let (agent, step) = tag(req);
    let request_headers: BTreeMap<String, String> = req
        .headers
        .iter()
        .filter(|(k, _)| redact::keep_header(k))
        .map(|(k, v)| (k.to_ascii_lowercase(), s.secrets.scrub(v)))
        .collect();

    // The call's place in its run, and in replay what it should be.
    let (run, epoch, seq, recorded) = {
        let mut c = s.current.lock().unwrap();
        let seq = c.next_seq;
        c.next_seq += 1;
        c.pending.insert(seq);
        // In replay nothing is forwarded: a call with nothing recorded for it is a mismatch.
        let recorded =
            (s.mode == Mode::Replay).then(|| c.pick(seq, &req.method, &stored_path, &request));
        (c.run, c.epoch, seq, recorded)
    };
    // A call that took a recording out of order waits for the call recorded at its own
    // position to arrive; if none does, the replay stops there, as for any other difference.
    let recorded = match recorded {
        Some(Pick::Answer(from, Some((i, at)))) => {
            s.settled.notify_all();
            let deadline = Instant::now() + REORDER_WAIT;
            let mut c = s.current.lock().unwrap();
            loop {
                if c.run != run || c.answered.get(at).copied().unwrap_or(true) {
                    break Some(Pick::Answer(from, None));
                }
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    c.answered[i] = false;
                    let expected = c.replay.as_ref().and_then(|r| r.get(at).cloned());
                    break Some(Pick::Mismatch(expected, None));
                }
                c = s.settled.wait_timeout(c, left).unwrap().0;
            }
        }
        other => {
            if other.is_some() {
                s.settled.notify_all();
            }
            other
        }
    };
    let settle = Settle {
        shared: s,
        run,
        epoch,
        seq,
        stored: std::cell::Cell::new(false),
    };
    let mut record = CallRecord {
        run,
        seq,
        provider,
        started,
        elapsed_ms: 0.0,
        method: req.method.clone(),
        path: stored_path.clone(),
        upstream: base.clone(),
        request: request.clone(),
        request_headers,
        status: 0,
        content_type: None,
        response: String::new(),
        stream: None,
        model: None,
        settings: BTreeMap::new(),
        text: None,
        tokens: Default::default(),
        reasoning: Default::default(),
        agent,
        step,
        cached: false,
        replayed: false,
        error: None,
    };

    let answer_from = |w: &mut TcpStream, from: &CallRecord| -> std::io::Result<()> {
        let mut r = http::Response::start(
            w,
            from.status,
            &[(
                "content-type".into(),
                from.content_type
                    .clone()
                    .unwrap_or_else(|| "application/json".into()),
            )],
        )?;
        match &from.stream {
            Some(chunks) => {
                for c in chunks {
                    r.chunk(c.data.as_bytes())?;
                }
            }
            None => r.chunk(from.response.as_bytes())?,
        }
        r.finish()
    };
    let finish = |mut record: CallRecord, t0: Instant| {
        record.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        // Stored first: a hook that fails must not leave the call unrecorded.
        let keep = s.collect.load(Ordering::Relaxed).then(|| record.clone());
        settle.stored.set(true);
        if let Some(r) = keep {
            // Only into the run it belongs to: a call that outlived its run is not kept.
            let mut c = s.current.lock().unwrap();
            if c.epoch == epoch {
                c.calls.push(r);
            }
        }
        s.hooks.after_call(&record);
    };

    if let Some(recorded) = recorded {
        // Replay.
        let from = match recorded {
            Pick::Answer(from, _) => from,
            Pick::Mismatch(expected, why) => {
                let m = Mismatch {
                    run,
                    seq,
                    expected: expected.as_ref().map(request_of),
                    got: Some(
                        json!({ "method": req.method, "path": stored_path, "body": request }),
                    ),
                };
                let message = match why {
                    Some(why) => format!("Logos replay stopped: {m}\n({why})"),
                    None => format!("Logos replay stopped: {m}"),
                };
                s.current.lock().unwrap().mismatch.get_or_insert(m);
                record.status = 409;
                record.error = Some(message.clone());
                finish(record, t0);
                return http::respond(w, 409, "application/json", &error_body(&message));
            }
        };
        let sent = answer_from(w, &from);
        let mut replayed = from.clone();
        replayed.run = run;
        replayed.seq = seq;
        replayed.started = record.started;
        replayed.replayed = true;
        replayed.cached = false;
        finish(replayed, t0);
        return sent;
    }

    if let Some(hit) = s.hooks.cached(&req.method, &stored_path, &request) {
        let sent = answer_from(w, &hit);
        let mut cached = hit;
        cached.run = run;
        cached.seq = seq;
        cached.started = record.started;
        cached.cached = true;
        cached.replayed = false;
        finish(cached, t0);
        return sent;
    }

    if let Err(why) = s.hooks.before_forward(provider) {
        record.status = 429;
        record.error = Some(why.clone());
        finish(record, t0);
        return http::respond(w, 429, "application/json", &error_body(&why));
    }

    // The answer is recorded whatever becomes of the model's connection: a client that closes
    // it (a timeout of its own, a crash) before the whole reply is sent doesn't lose the call.
    let got = forward(s, req, &base, &path, w, Some(t0));
    if got.abandoned {
        // The client closed its connection before it heard anything: the model never saw an
        // answer to this call, so it is not a call of the run (see [`Abandoned`]).
        {
            let mut c = s.current.lock().unwrap();
            if c.epoch == epoch {
                c.abandoned.push(Abandoned {
                    run,
                    arrival_seq: seq,
                    started: record.started.clone(),
                    waited_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    method: record.method.clone(),
                    path: stored_path.clone(),
                    request: request.clone(),
                    agent: record.agent.clone(),
                    step: record.step.clone(),
                });
            }
        }
        settle.stored.set(true);
        return Err(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "the model's client closed its connection before the answer",
        ));
    }
    record.status = got.status;
    record.content_type = got.content_type;
    record.error = got.error.or_else(|| {
        got.client_error.as_ref().map(|e| {
            format!(
                "the model's client closed its connection before the whole reply was sent \
                 ({e}); the call was answered and is recorded in full"
            )
        })
    });
    let streamed = got.chunks.len() > 1
        || record
            .content_type
            .as_deref()
            .is_some_and(|t| t.contains("event-stream") || t.contains("ndjson"))
        || request.get("stream").and_then(Value::as_bool) == Some(true);
    record.response = s.secrets.scrub(
        &got.chunks
            .iter()
            .map(|c| c.data.as_str())
            .collect::<String>(),
    );
    if streamed {
        record.stream = Some(
            got.chunks
                .into_iter()
                .map(|c| Chunk {
                    ms: c.ms,
                    data: s.secrets.scrub(&c.data),
                })
                .collect(),
        );
    }
    // Reading the reply must not lose the call: if it panics, the reply is recorded unread.
    let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        extract(provider, &path, &request, &record.response, streamed)
    }))
    .unwrap_or_else(|_| {
        record.error.get_or_insert_with(|| {
            "Logos couldn't read this reply (an internal error); it is recorded as received, \
             without its text and token counts"
                .into()
        });
        Default::default()
    });
    record.model = x.model;
    record.settings = x.settings;
    record.text = x.text;
    record.tokens = x.tokens;
    record.reasoning = x.reasoning;
    finish(record, t0);
    Ok(())
}

/// Marks a call as stored, or abandoned, when its handler returns. A call that took its
/// number but ended without a record is noted in the run's `lost` list, so the gap is never
/// silent.
struct Settle<'a> {
    shared: &'a Shared,
    run: u64,
    epoch: u64,
    seq: u64,
    stored: std::cell::Cell<bool>,
}

impl Drop for Settle<'_> {
    fn drop(&mut self) {
        let mut c = match self.shared.current.lock() {
            Ok(c) => c,
            Err(poisoned) => poisoned.into_inner(),
        };
        if c.epoch != self.epoch {
            // Its run is over and was told which calls were still waiting.
        } else if !self.stored.get() {
            let why = if std::thread::panicking() {
                "the proxy's handler for it failed unexpectedly"
            } else {
                "the proxy's handler for it ended before storing it"
            };
            c.lost.push(format!(
                "language model call {} of run {} was answered but is not in the recording: {why}",
                self.seq, self.run
            ));
        }
        if c.epoch == self.epoch {
            c.pending.remove(&self.seq);
        }
        self.shared.settled.notify_all();
    }
}

struct Forwarded {
    status: u16,
    content_type: Option<String>,
    chunks: Vec<Chunk>,
    error: Option<String>,
    /// Why the reply couldn't be sent on to the model's client (it closed its connection),
    /// when that happened: the call is still recorded.
    client_error: Option<String>,
    /// The client closed its connection before any of the answer reached it (only looked for
    /// when `t0` is given, for a call that is being recorded).
    abandoned: bool,
}

/// How often a call waiting for its provider looks for its client having gone.
const WATCH_EVERY: std::time::Duration = std::time::Duration::from_millis(250);

/// Whether the other end of `w` has closed it (or reset it). Nothing is read: a request that
/// the client sent ahead on the same connection stays where it is.
fn client_gone(w: &TcpStream) -> bool {
    if w.set_nonblocking(true).is_err() {
        return false;
    }
    let gone = match w.peek(&mut [0u8; 1]) {
        Ok(n) => n == 0,
        Err(e) => {
            e.kind() != std::io::ErrorKind::WouldBlock
                && e.kind() != std::io::ErrorKind::Interrupted
        }
    };
    let _ = w.set_nonblocking(false);
    gone
}

/// Replaces key placeholders in a header value or path with the keys' values, when they may
/// go to `base`.
fn put_keys(s: &Shared, text: &str, base: &str) -> Result<String, String> {
    if !text.contains(KEY_PLACEHOLDER) {
        return Ok(text.to_owned());
    }
    let host = base
        .split_once("://")
        .map(|(scheme, r)| format!("{scheme}://{}", r.split('/').next().unwrap_or("")))
        .unwrap_or_else(|| base.to_owned());
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(KEY_PLACEHOLDER) {
        out.push_str(&rest[..at]);
        let after = &rest[at + KEY_PLACEHOLDER.len()..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        let name = &after[..end];
        let value = s
            .keys
            .as_ref()
            .and_then(|k| k.key(name, &host))
            .ok_or_else(|| {
                format!(
                    "Logos doesn't send {name} to {host}: a key goes only to its own provider, \
                 and must be set in Logos's provider settings"
                )
            })?;
        out.push_str(&value);
        rest = &after[end..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Request headers not passed on: the connection's own, the tag, and `accept-encoding` (the
/// proxy asks for what it can read and gives the client the body uncompressed).
fn forward_header(name: &str) -> bool {
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "host"
            | "content-length"
            | "connection"
            | "keep-alive"
            | "proxy-connection"
            | "proxy-authorization"
            | "transfer-encoding"
            | "te"
            | "upgrade"
            | "accept-encoding"
    ) && !name.eq_ignore_ascii_case(TAG_HEADER)
}

/// Response headers not passed back.
fn back_header(name: &str) -> bool {
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "content-length"
            | "connection"
            | "keep-alive"
            | "transfer-encoding"
            | "content-encoding"
            | "trailer"
            | "upgrade"
    )
}

/// Sends a request on and streams the response back as it arrives. With `t0`, the chunks are
/// collected with their times for the record.
fn forward(
    s: &Shared,
    req: &Request,
    base: &str,
    path: &str,
    w: &mut TcpStream,
    t0: Option<Instant>,
) -> Forwarded {
    let refuse = |w: &mut TcpStream, message: String| -> Forwarded {
        let client_error = http::respond(w, 403, "application/json", &error_body(&message))
            .err()
            .map(|e| e.to_string());
        Forwarded {
            status: 403,
            content_type: None,
            chunks: Vec::new(),
            error: Some(message),
            client_error,
            abandoned: false,
        }
    };
    let path = match put_keys(s, path, base) {
        Ok(p) => p,
        Err(message) => return refuse(w, message),
    };
    let mut headers: Vec<(String, String)> = Vec::with_capacity(req.headers.len());
    for (k, v) in &req.headers {
        match put_keys(s, v, base) {
            Ok(v) => headers.push((k.clone(), v)),
            Err(message) => return refuse(w, message),
        }
    }
    let url = format!("{base}{path}");
    let agent = if url.starts_with("http://") {
        &s.direct
    } else {
        &s.https
    };
    let mut b = ureq::http::Request::builder()
        .method(req.method.as_str())
        .uri(&url);
    for (k, v) in &headers {
        if forward_header(k) {
            b = b.header(k.as_str(), v.as_str());
        }
    }
    let result = match b.body(req.body.clone()) {
        Ok(r) => {
            // The provider is waited for on its own thread, so that a call whose client has
            // gone (it timed out and asked again) is noticed and let go, not waited on for
            // as long as the provider takes, which may be for ever.
            let agent = agent.clone();
            let empty = req.body.is_empty();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let result = if empty {
                    let (parts, _) = r.into_parts();
                    agent.run(ureq::http::Request::from_parts(parts, ()))
                } else {
                    agent.run(r)
                };
                let _ = tx.send(result);
            });
            loop {
                match rx.recv_timeout(WATCH_EVERY) {
                    Ok(result) => break result,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        if t0.is_some() && client_gone(w) {
                            return Forwarded::abandoned();
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        break Err(ureq::Error::Io(std::io::Error::other(
                            "the thread waiting for the provider ended unexpectedly",
                        )));
                    }
                }
            }
        }
        Err(e) => {
            let message =
                format!("Logos's recording proxy couldn't build the request to {url}: {e}");
            let client_error = http::respond(w, 400, "application/json", &error_body(&message))
                .err()
                .map(|e| e.to_string());
            return Forwarded {
                status: 400,
                content_type: None,
                chunks: Vec::new(),
                error: Some(message),
                client_error,
                abandoned: false,
            };
        }
    };
    let response = match result {
        Ok(r) => r,
        Err(e) => {
            let message = format!("Logos's recording proxy couldn't reach {base}: {e}");
            let client_error = http::respond(w, 502, "application/json", &error_body(&message))
                .err()
                .map(|e| e.to_string());
            return Forwarded {
                status: 502,
                content_type: None,
                chunks: Vec::new(),
                error: Some(message),
                client_error,
                abandoned: false,
            };
        }
    };
    if t0.is_some() && client_gone(w) {
        // The answer came after the client left, and nothing of it has been sent.
        return Forwarded::abandoned();
    }
    let status = response.status().as_u16();
    let headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .filter(|(k, _)| back_header(k.as_str()))
        .map(|(k, v)| (k.as_str().to_owned(), v.to_str().unwrap_or("").to_owned()))
        .collect();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    // The upstream's answer is read to the end whether or not the model's client is still
    // there, so the call is recorded in full.
    let mut client_error: Option<String> = None;
    let mut out = match http::Response::start(w, status, &headers) {
        Ok(o) => Some(o),
        Err(e) => {
            client_error = Some(e.to_string());
            None
        }
    };
    let mut body = response.into_body().into_reader();
    let mut buf = vec![0u8; 16 * 1024];
    let mut chunks = Vec::new();
    // Bytes of a character split between reads, kept for the next chunk's text.
    let mut pending: Vec<u8> = Vec::new();
    let mut error = None;
    loop {
        let n = match http::read_some(&mut body as &mut dyn Read, &mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                error = Some(format!("the response from {base} was cut off: {e}"));
                break;
            }
        };
        if let Some(o) = out.as_mut()
            && let Err(e) = o.chunk(&buf[..n])
        {
            client_error = Some(e.to_string());
            out = None;
        }
        if let Some(t0) = t0 {
            pending.extend_from_slice(&buf[..n]);
            let valid = match std::str::from_utf8(&pending) {
                Ok(_) => pending.len(),
                Err(e) if e.error_len().is_none() => e.valid_up_to(),
                Err(_) => pending.len(),
            };
            let text = String::from_utf8_lossy(&pending[..valid]).into_owned();
            pending.drain(..valid);
            if !text.is_empty() {
                chunks.push(Chunk {
                    ms: t0.elapsed().as_secs_f64() * 1000.0,
                    data: text,
                });
            }
        }
    }
    if !pending.is_empty()
        && let Some(t0) = t0
    {
        chunks.push(Chunk {
            ms: t0.elapsed().as_secs_f64() * 1000.0,
            data: String::from_utf8_lossy(&pending).into_owned(),
        });
    }
    if let Some(o) = out
        && let Err(e) = o.finish()
    {
        client_error = Some(e.to_string());
    }
    Forwarded {
        status,
        content_type,
        chunks,
        error,
        client_error,
        abandoned: false,
    }
}

impl Forwarded {
    fn abandoned() -> Forwarded {
        Forwarded {
            status: 0,
            content_type: None,
            chunks: Vec::new(),
            error: None,
            client_error: None,
            abandoned: true,
        }
    }
}
