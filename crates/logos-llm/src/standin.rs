//! A stand-in provider for tests (feature `stand-in`): a server on `127.0.0.1` that answers
//! language model calls in each provider's own wire format, so recording, replay and budgets
//! can be checked end to end with no provider, no key and no compute.
//!
//! - Anthropic's Messages API (`/v1/messages`), whole or as server-sent events, with a
//!   thinking block when the request turns thinking on.
//! - OpenAI's chat completions (`/chat/completions`), whole or as server-sent events with
//!   `[DONE]` and, when asked (`stream_options.include_usage`), a last chunk with the usage;
//!   vLLM and most cluster model servers answer the same way. `reasoning_content` comes back
//!   when the request sets `reasoning_effort`, as reasoning models on vLLM return it.
//! - Ollama's own API (`/api/chat`, `/api/generate`), streamed by default as JSON lines, one
//!   per piece, as Ollama does, or whole with `"stream": false`; `thinking` with `"think": true`.
//! - Google's Gemini API (`:generateContent`, `:streamGenerateContent` with `alt=sse`).
//! - The decision APIs: Jev's `/v1/systemone`, Microsoft-Decision-1's
//!   `/providers/microsoft/v1/systemone` (Jev's shape), OpenAI's `/v1/decisions` (a request
//!   with `input` and a `questions` list) and Perplexity's `/v1/decisions` (a request with
//!   `state` and a `questions` object), each answering a choice, predicate or score with
//!   probabilities that follow from the seed and the situation, the same for every provider.
//! - The model lists clients sometimes ask for first (`/v1/models`, `/api/tags`).
//!
//! Replies are deterministic for a seed and a request and vary between requests. Requests
//! that ask for a format get it, as the LLM bridge asks: "Answer with exactly one of: ..." is
//! answered with one of the options, "Answer with one number between L and H" with a number
//! in the range, "Answer with one JSON object with these keys: ..." with such an object.
//! Token counts are about a quarter of the characters, as for English text.

use std::io::BufReader;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::http::{self, Request};

/// One request the stand-in received.
#[derive(Debug, Clone)]
pub struct Received {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// Answers a prompt itself instead of the stand-in's own replies; `None` leaves it to them.
pub type Responder = dyn Fn(&str) -> Option<String> + Send + Sync;

struct Shared {
    seed: u64,
    responder: Option<Arc<Responder>>,
    received: Mutex<Vec<Received>>,
    /// Open connections, closed by `stop`.
    connections: Mutex<Vec<TcpStream>>,
    stop: AtomicBool,
    /// Between the pieces of a stream.
    pause: Duration,
    /// Whether whole replies carry a usage block; some servers (and some settings) don't.
    usage: bool,
}

/// The stand-in server. It stops when dropped.
pub struct StandIn {
    addr: SocketAddr,
    shared: Arc<Shared>,
}

impl StandIn {
    /// Starts a stand-in whose replies follow from `seed`.
    pub fn start(seed: u64) -> std::io::Result<StandIn> {
        StandIn::start_with(seed, None)
    }

    /// Like [`StandIn::start`], but its whole (not streamed) replies carry no usage block, as
    /// with a server that doesn't report tokens: for checking that counts stay empty.
    pub fn start_without_usage(seed: u64) -> std::io::Result<StandIn> {
        StandIn::start_inner(seed, None, false)
    }

    pub fn start_with(seed: u64, responder: Option<Arc<Responder>>) -> std::io::Result<StandIn> {
        StandIn::start_inner(seed, responder, true)
    }

    fn start_inner(
        seed: u64,
        responder: Option<Arc<Responder>>,
        usage: bool,
    ) -> std::io::Result<StandIn> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            seed,
            responder,
            received: Mutex::new(Vec::new()),
            connections: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false),
            pause: Duration::from_millis(2),
            usage,
        });
        let s = shared.clone();
        std::thread::Builder::new()
            .name("logos-llm-stand-in".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if s.stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    if let Ok(c) = stream.try_clone() {
                        s.connections.lock().unwrap().push(c);
                    }
                    let s = s.clone();
                    let _ = std::thread::Builder::new()
                        .name("logos-llm-stand-in-call".into())
                        .spawn(move || serve(&s, stream));
                }
            })?;
        Ok(StandIn { addr, shared })
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The requests so far, in the order they arrived.
    pub fn received(&self) -> Vec<Received> {
        self.shared.received.lock().unwrap().clone()
    }

    /// How many language model calls it answered (model lists not counted).
    pub fn calls(&self) -> usize {
        self.received()
            .iter()
            .filter(|r| r.method.eq_ignore_ascii_case("POST"))
            .count()
    }

    /// Stops listening and closes every open connection: after it, nothing answers at the
    /// stand-in's address.
    pub fn stop(&self) {
        if self.shared.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = TcpStream::connect(self.addr);
        for c in self.shared.connections.lock().unwrap().drain(..) {
            let _ = c.shutdown(std::net::Shutdown::Both);
        }
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.stop();
    }
}

fn serve(s: &Shared, stream: TcpStream) {
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    let mut w = stream;
    while let Ok(Some(req)) = http::read_request(&mut reader) {
        if s.stop.load(Ordering::SeqCst) {
            break;
        }
        // A client that names the whole URL (the stand-in as its HTTP proxy) is answered too.
        let path = match req.target.strip_prefix("http://") {
            Some(rest) => rest.find('/').map_or("/", |i| &rest[i..]).to_owned(),
            None => req.target.clone(),
        };
        s.received.lock().unwrap().push(Received {
            method: req.method.clone(),
            path: path.clone(),
            headers: req.headers.clone(),
            body: String::from_utf8_lossy(&req.body).into_owned(),
        });
        if answer(s, &req, &path, &mut w).is_err() {
            break;
        }
    }
}

fn not_found(w: &mut TcpStream, path: &str) -> std::io::Result<()> {
    let body =
        json!({"error": {"message": format!("the stand-in provider doesn't answer {path}")}});
    http::respond(w, 404, "application/json", body.to_string().as_bytes())
}

fn answer(s: &Shared, req: &Request, path: &str, w: &mut TcpStream) -> std::io::Result<()> {
    let route = path.split('?').next().unwrap_or(path);
    if req.method.eq_ignore_ascii_case("GET") {
        return if route.ends_with("/models") {
            let body = json!({"object": "list", "data": [
                {"id": "stand-in", "object": "model", "created": 1_700_000_000, "owned_by": "logos"}]});
            http::respond(w, 200, "application/json", body.to_string().as_bytes())
        } else if route.ends_with("/api/tags") {
            let body = json!({"models": [{"name": "stand-in:latest", "model": "stand-in:latest", "size": 0}]});
            http::respond(w, 200, "application/json", body.to_string().as_bytes())
        } else if route.ends_with("/api/version") {
            http::respond(
                w,
                200,
                "application/json",
                br#"{"version":"0.0.0-stand-in"}"#,
            )
        } else {
            not_found(w, path)
        };
    }
    let request: Value = match serde_json::from_slice(&req.body) {
        Ok(v) => v,
        Err(e) => {
            let body = json!({"error": {"message": format!("the request isn't JSON: {e}")}});
            return http::respond(w, 400, "application/json", body.to_string().as_bytes());
        }
    };
    if route.ends_with("/systemone") || route.ends_with("/decisions") {
        return decision(s, &request, route, w);
    }
    if crate::provider::is_embedding(route) {
        return embedding(s, &request, route, w);
    }
    let call = Call::new(s, &request, &req.body);
    if route.ends_with("/v1/messages") {
        anthropic(s, &call, &request, w)
    } else if route.ends_with("/chat/completions") {
        openai(s, &call, &request, w)
    } else if route.ends_with("/api/chat") || route.ends_with("/api/generate") {
        ollama(s, &call, &request, route.ends_with("/api/chat"), w)
    } else if route.contains(":generateContent") || route.contains(":streamGenerateContent") {
        google(s, &call, route, path.contains("alt=sse"), w)
    } else {
        not_found(w, path)
    }
}

/// The stand-in's embedding of a text: counts of its letter triples in `dim` places, scaled to
/// length 1 and rounded to eight decimals. Texts that share letters are close, so a demo's
/// nearest neighbors mean something; the numbers are the same on every platform.
pub fn embed_text(text: &str, dim: usize) -> Vec<f64> {
    let dim = dim.max(1);
    let padded: Vec<char> = format!(" {} ", text.to_lowercase()).chars().collect();
    let mut counts = vec![0u32; dim];
    for w in padded.windows(3) {
        let s: String = w.iter().collect();
        counts[(fnv(0, s.as_bytes()) % dim as u64) as usize] += 1;
    }
    let norm = counts
        .iter()
        .map(|c| f64::from(*c) * f64::from(*c))
        .sum::<f64>()
        .sqrt();
    counts
        .iter()
        .map(|c| {
            if norm == 0.0 {
                0.0
            } else {
                (f64::from(*c) / norm * 1e8).round() / 1e8
            }
        })
        .collect()
}

/// An embedding call in OpenAI's, Ollama's or Google's format.
fn embedding(s: &Shared, request: &Value, route: &str, w: &mut TcpStream) -> std::io::Result<()> {
    let model = request
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("stand-in-embed")
        .to_owned();
    let dim = request
        .get("dimensions")
        .or_else(|| request.get("outputDimensionality"))
        .and_then(Value::as_u64)
        .unwrap_or(16) as usize;
    let text_of = |v: &Value| -> String {
        match v {
            Value::String(t) => t.clone(),
            Value::Array(a) => a
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" "),
            _ => String::new(),
        }
    };
    let google = route.contains(":embedContent");
    let text = if google {
        request
            .pointer("/content/parts/0/text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    } else {
        request.get("input").map(text_of).unwrap_or_default()
    };
    let vector = embed_text(&text, dim);
    let n = tokens(&text);
    let body = if google {
        json!({"embedding": {"values": vector}})
    } else if route.ends_with("/api/embed") {
        json!({"model": model, "embeddings": [vector], "total_duration": 1,
            "load_duration": 1, "prompt_eval_count": n})
    } else {
        json!({"object": "list", "model": model,
            "data": [{"object": "embedding", "index": 0, "embedding": vector}],
            "usage": {"prompt_tokens": n, "total_tokens": n}})
    };
    send_whole(s, w, body)
}

/// What a request is answered with.
struct Call {
    model: String,
    text: String,
    thinking: String,
    input_tokens: u64,
    output_tokens: u64,
    /// For ids, the same for the same request.
    key: u64,
}

impl Call {
    fn new(s: &Shared, request: &Value, body: &[u8]) -> Call {
        let key = fnv(s.seed, body);
        let (all, last) = prompt_text(request);
        let text = s
            .responder
            .as_ref()
            .and_then(|r| r(&last))
            .unwrap_or_else(|| reply(key, &last));
        let thinking = format!(
            "The question asks for {}; weighing it, {}",
            last.chars().take(40).collect::<String>(),
            words(key ^ 0x5eed, 6, 10).to_lowercase()
        );
        Call {
            model: request
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or("stand-in")
                .to_owned(),
            input_tokens: tokens(&all),
            output_tokens: tokens(&text),
            text,
            thinking,
            key,
        }
    }

    /// The reply in pieces of a few words, as a stream sends it.
    fn pieces(&self) -> Vec<String> {
        pieces(&self.text)
    }
}

fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for (i, w) in text.split_inclusive(' ').enumerate() {
        cur.push_str(w);
        if i % 3 == 2 {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() || out.is_empty() {
        out.push(cur);
    }
    out
}

/// FNV-1a over the seed and the bytes: stable across runs and platforms.
fn fnv(seed: u64, bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed.to_le_bytes().iter().chain(bytes) {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// SplitMix64.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn tokens(text: &str) -> u64 {
    (text.chars().count() as u64).div_ceil(4).max(1)
}

const VOCABULARY: &[&str] = &[
    "the",
    "grass",
    "herd",
    "rain",
    "season",
    "share",
    "graze",
    "rest",
    "move",
    "north",
    "water",
    "keep",
    "cooperate",
    "neighbors",
    "commons",
    "fish",
    "harvest",
    "less",
    "more",
    "wait",
    "trust",
    "village",
    "field",
    "dry",
    "stock",
    "plan",
    "together",
    "alone",
    "today",
    "next",
    "year",
    "risk",
    "market",
    "price",
    "land",
    "fence",
    "river",
    "seed",
    "store",
    "sell",
];

/// `n` to `m` words from the vocabulary, as a sentence.
fn words(key: u64, n: u64, m: u64) -> String {
    let mut state = key;
    let count = n + next(&mut state) % (m - n + 1);
    let mut out: Vec<&str> = (0..count)
        .map(|_| VOCABULARY[(next(&mut state) % VOCABULARY.len() as u64) as usize])
        .collect();
    let first = out[0];
    let mut text = String::new();
    let mut chars = first.chars();
    if let Some(c) = chars.next() {
        text.extend(c.to_uppercase());
        text.push_str(chars.as_str());
    }
    out.remove(0);
    for w in out {
        text.push(' ');
        text.push_str(w);
    }
    text.push('.');
    text
}

/// The reply to a prompt: in the format it asks for, else a sentence.
fn reply(key: u64, prompt: &str) -> String {
    let mut state = key;
    let asked = |phrase: &str| {
        prompt.lines().find_map(|l| {
            let at = l.find(phrase)?;
            Some(
                l[at + phrase.len()..]
                    .trim()
                    .trim_end_matches('.')
                    .to_owned(),
            )
        })
    };
    if let Some(list) = asked("Answer with exactly one of:") {
        let options: Vec<&str> = list.split(", ").filter(|o| !o.is_empty()).collect();
        if !options.is_empty() {
            return options[(next(&mut state) % options.len() as u64) as usize].to_owned();
        }
    }
    if let Some(range) = asked("Answer with one number between") {
        let bounds: Vec<f64> = range
            .split(" and ")
            .filter_map(|b| b.trim().parse().ok())
            .collect();
        if let [lo, hi] = bounds[..]
            && lo <= hi
        {
            let f = (next(&mut state) % 10_001) as f64 / 10_000.0;
            let n = lo + f * (hi - lo);
            return if lo.fract() == 0.0 && hi.fract() == 0.0 {
                format!("{}", n.round())
            } else {
                format!("{n:.2}")
            };
        }
    }
    if prompt.contains("Answer with one number") {
        return format!("{}", next(&mut state) % 100);
    }
    if let Some(keys) = asked("Answer with one JSON object with these keys:") {
        let obj: serde_json::Map<String, Value> = keys
            .split(", ")
            .filter(|k| !k.is_empty())
            .map(|k| (k.to_owned(), json!(next(&mut state) % 11)))
            .collect();
        return Value::Object(obj).to_string();
    }
    words(key, 5, 18)
}

/// The text of a request's prompts (system included), and the last user message's text.
fn prompt_text(request: &Value) -> (String, String) {
    fn content(c: &Value) -> String {
        match c {
            Value::String(s) => s.clone(),
            Value::Array(parts) => parts
                .iter()
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        }
    }
    let mut all = String::new();
    let mut last = String::new();
    for key in ["system", "systemInstruction", "prompt"] {
        if let Some(v) = request.get(key) {
            let t = match v.get("parts") {
                Some(parts) => content(parts),
                None => content(v),
            };
            all.push_str(&t);
            all.push('\n');
            if key == "prompt" {
                last = t;
            }
        }
    }
    let messages = request
        .get("messages")
        .or_else(|| request.get("contents"))
        .and_then(Value::as_array);
    for m in messages.into_iter().flatten() {
        let t = match m.get("parts") {
            Some(parts) => content(parts),
            None => content(m.get("content").unwrap_or(&Value::Null)),
        };
        all.push_str(&t);
        all.push('\n');
        if m.get("role").and_then(Value::as_str) == Some("user") {
            last = t;
        }
    }
    (all, last)
}

fn sse(
    w: &mut http::Response<'_>,
    event: Option<&str>,
    data: &Value,
    pause: Duration,
) -> std::io::Result<()> {
    let text = match event {
        Some(e) => format!("event: {e}\ndata: {data}\n\n"),
        None => format!("data: {data}\n\n"),
    };
    w.chunk(text.as_bytes())?;
    std::thread::sleep(pause);
    Ok(())
}

fn event_stream(w: &mut TcpStream) -> std::io::Result<http::Response<'_>> {
    http::Response::start(
        w,
        200,
        &[
            (
                "content-type".into(),
                "text/event-stream; charset=utf-8".into(),
            ),
            ("cache-control".into(), "no-cache".into()),
        ],
    )
}

/// `n` positive weights from `key`, scaled to sum to 1: the same key, the same probabilities.
fn probabilities(key: u64, n: usize) -> Vec<f64> {
    let mut state = key;
    let w: Vec<f64> = (0..n)
        .map(|_| (1 + next(&mut state) % 100) as f64)
        .collect();
    let total: f64 = w.iter().sum();
    w.iter().map(|x| x / total).collect()
}

/// A decision API's answer. The probabilities depend on the seed and the situation
/// only, so a model's choices don't depend on which provider is asked.
fn decision(s: &Shared, request: &Value, route: &str, w: &mut TcpStream) -> std::io::Result<()> {
    let model = request
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("stand-in")
        .to_owned();
    let situation = request
        .get("state")
        .or_else(|| request.get("input"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let key = fnv(s.seed, situation.as_bytes());
    let usage = json!({"input_tokens": tokens(&situation), "output_tokens": 1});
    let bad = |w: &mut TcpStream, why: &str| {
        let body = json!({"error": {"message": why}});
        http::respond(w, 400, "application/json", body.to_string().as_bytes())
    };
    let body = if request.get("input").is_some() && route.ends_with("/decisions") {
        // OpenAI: a list of questions, each answered in its own type.
        let Some(questions) = request.get("questions").and_then(Value::as_array) else {
            return bad(w, "questions must be a list");
        };
        let mut answers = Vec::new();
        for (i, q) in questions.iter().enumerate() {
            let name = q.get("name").cloned().unwrap_or(Value::Null);
            let k = key ^ (i as u64 + 1);
            answers.push(match q.get("type").and_then(Value::as_str) {
                Some("predicate") => {
                    let p = probabilities(k, 2)[0];
                    json!({"type": "predicate", "name": name, "probability": p})
                }
                Some("score") => {
                    let levels = q["levels"].as_array().cloned().unwrap_or_default();
                    let p = probabilities(k, levels.len().max(1));
                    json!({"type": "score", "name": name, "probabilities": levels.iter()
                        .zip(&p).map(|(l, p)| json!({"label": l["label"], "probability": p}))
                        .collect::<Vec<_>>()})
                }
                _ => {
                    let choices = q["choices"].as_array().cloned().unwrap_or_default();
                    let p = probabilities(k, choices.len().max(1));
                    let best = (0..p.len())
                        .max_by(|a, b| p[*a].total_cmp(&p[*b]))
                        .unwrap_or(0);
                    json!({"type": "choice", "name": name,
                        "choice": choices.get(best).map(|c| c["value"].clone()),
                        "confidence": p[best],
                        "probabilities": choices.iter().zip(&p)
                            .map(|(c, p)| json!({"value": c["value"], "probability": p}))
                            .collect::<Vec<_>>()})
                }
            });
        }
        json!({"model": model, "answers": answers, "usage": usage})
    } else {
        // Jev, Microsoft-Decision-1 and Perplexity: a `questions` object, answered by name.
        let Some(questions) = request.get("questions").and_then(Value::as_object) else {
            return bad(w, "questions must be an object");
        };
        let mut answers = serde_json::Map::new();
        for (i, (name, q)) in questions.iter().enumerate() {
            let k = key ^ (i as u64 + 1);
            let a = match q.get("type").and_then(Value::as_str) {
                Some("noul") => json!({"type": "noul", "noul": probabilities(k, 2)[0]}),
                Some("score") => {
                    let n = q["criteria"].as_array().map_or(1, Vec::len).max(1);
                    let p = probabilities(k, n);
                    json!({"type": "score", "probabilities": p.iter().enumerate()
                        .map(|(i, p)| (i.to_string(), json!(p)))
                        .collect::<serde_json::Map<_, _>>()})
                }
                _ => {
                    let names: Vec<String> = q["criteria"]
                        .as_object()
                        .map(|o| o.keys().cloned().collect())
                        .unwrap_or_default();
                    let p = probabilities(k, names.len().max(1));
                    let best = (0..p.len())
                        .max_by(|a, b| p[*a].total_cmp(&p[*b]))
                        .unwrap_or(0);
                    json!({"type": "choice", "choice": names.get(best), "confidence": p[best],
                        "probabilities": names.iter().zip(&p)
                            .map(|(n, p)| (n.clone(), json!(p)))
                            .collect::<serde_json::Map<_, _>>()})
                }
            };
            answers.insert(name.clone(), a);
        }
        json!({"model": model, "answers": answers, "usage": usage})
    };
    http::respond(w, 200, "application/json", body.to_string().as_bytes())
}

/// A whole reply, without its usage block if the stand-in is set to leave it out.
fn send_whole(s: &Shared, w: &mut TcpStream, mut body: Value) -> std::io::Result<()> {
    if !s.usage
        && let Some(o) = body.as_object_mut()
    {
        for k in ["usage", "usageMetadata", "prompt_eval_count", "eval_count"] {
            o.remove(k);
        }
    }
    http::respond(w, 200, "application/json", body.to_string().as_bytes())
}

fn streamed(request: &Value) -> bool {
    request.get("stream").and_then(Value::as_bool) == Some(true)
}

fn anthropic(s: &Shared, c: &Call, request: &Value, w: &mut TcpStream) -> std::io::Result<()> {
    let thinks = request.pointer("/thinking/type").and_then(Value::as_str) == Some("enabled");
    let id = format!("msg_standin_{:016x}", c.key);
    let signature = format!("standin-signature-{:08x}", c.key as u32);
    if !streamed(request) {
        let mut content = Vec::new();
        if thinks {
            content
                .push(json!({"type": "thinking", "thinking": c.thinking, "signature": signature}));
        }
        content.push(json!({"type": "text", "text": c.text}));
        let body = json!({
            "id": id, "type": "message", "role": "assistant", "model": c.model,
            "content": content, "stop_reason": "end_turn", "stop_sequence": null,
            "usage": {"input_tokens": c.input_tokens, "output_tokens": c.output_tokens},
        });
        return send_whole(s, w, body);
    }
    let p = s.pause;
    let mut r = event_stream(w)?;
    sse(
        &mut r,
        Some("message_start"),
        &json!({"type": "message_start", "message": {
        "id": id, "type": "message", "role": "assistant", "model": c.model, "content": [],
        "stop_reason": null, "stop_sequence": null,
        "usage": {"input_tokens": c.input_tokens, "output_tokens": 1}}}),
        p,
    )?;
    let mut index = 0;
    if thinks {
        sse(
            &mut r,
            Some("content_block_start"),
            &json!({"type": "content_block_start", "index": 0,
            "content_block": {"type": "thinking", "thinking": "", "signature": ""}}),
            p,
        )?;
        for piece in pieces(&c.thinking) {
            sse(
                &mut r,
                Some("content_block_delta"),
                &json!({"type": "content_block_delta", "index": 0,
                "delta": {"type": "thinking_delta", "thinking": piece}}),
                p,
            )?;
        }
        sse(
            &mut r,
            Some("content_block_delta"),
            &json!({"type": "content_block_delta", "index": 0,
            "delta": {"type": "signature_delta", "signature": signature}}),
            p,
        )?;
        sse(
            &mut r,
            Some("content_block_stop"),
            &json!({"type": "content_block_stop", "index": 0}),
            p,
        )?;
        index = 1;
    }
    sse(
        &mut r,
        Some("content_block_start"),
        &json!({"type": "content_block_start", "index": index,
        "content_block": {"type": "text", "text": ""}}),
        p,
    )?;
    sse(&mut r, Some("ping"), &json!({"type": "ping"}), p)?;
    for piece in c.pieces() {
        sse(
            &mut r,
            Some("content_block_delta"),
            &json!({"type": "content_block_delta", "index": index,
            "delta": {"type": "text_delta", "text": piece}}),
            p,
        )?;
    }
    sse(
        &mut r,
        Some("content_block_stop"),
        &json!({"type": "content_block_stop", "index": index}),
        p,
    )?;
    sse(
        &mut r,
        Some("message_delta"),
        &json!({"type": "message_delta",
        "delta": {"stop_reason": "end_turn", "stop_sequence": null},
        "usage": {"output_tokens": c.output_tokens}}),
        p,
    )?;
    sse(
        &mut r,
        Some("message_stop"),
        &json!({"type": "message_stop"}),
        p,
    )?;
    r.finish()
}

fn openai(s: &Shared, c: &Call, request: &Value, w: &mut TcpStream) -> std::io::Result<()> {
    let id = format!("chatcmpl-standin{:016x}", c.key);
    let created = 1_700_000_000 + (c.key % 100_000_000);
    let reasons = request.get("reasoning_effort").is_some();
    let usage = |reasoning: u64| {
        json!({"prompt_tokens": c.input_tokens, "completion_tokens": c.output_tokens + reasoning,
            "total_tokens": c.input_tokens + c.output_tokens + reasoning,
            "completion_tokens_details": {"reasoning_tokens": reasoning}})
    };
    let reasoning_tokens = if reasons { tokens(&c.thinking) } else { 0 };
    if !streamed(request) {
        let mut message = json!({"role": "assistant", "content": c.text});
        if reasons {
            message["reasoning_content"] = json!(c.thinking);
        }
        let body = json!({
            "id": id, "object": "chat.completion", "created": created, "model": c.model,
            "choices": [{"index": 0, "message": message, "logprobs": null, "finish_reason": "stop"}],
            "usage": usage(reasoning_tokens),
        });
        return send_whole(s, w, body);
    }
    let p = s.pause;
    let chunk = |delta: Value, finish: Value| {
        json!({"id": id, "object": "chat.completion.chunk", "created": created, "model": c.model,
            "choices": [{"index": 0, "delta": delta, "logprobs": null, "finish_reason": finish}]})
    };
    let mut r = event_stream(w)?;
    sse(
        &mut r,
        None,
        &chunk(json!({"role": "assistant", "content": ""}), Value::Null),
        p,
    )?;
    if reasons {
        for piece in pieces(&c.thinking) {
            sse(
                &mut r,
                None,
                &chunk(json!({"reasoning_content": piece}), Value::Null),
                p,
            )?;
        }
    }
    for piece in c.pieces() {
        sse(
            &mut r,
            None,
            &chunk(json!({"content": piece}), Value::Null),
            p,
        )?;
    }
    sse(&mut r, None, &chunk(json!({}), json!("stop")), p)?;
    if request
        .pointer("/stream_options/include_usage")
        .and_then(Value::as_bool)
        == Some(true)
    {
        sse(
            &mut r,
            None,
            &json!({"id": id, "object": "chat.completion.chunk", "created": created,
            "model": c.model, "choices": [], "usage": usage(reasoning_tokens)}),
            p,
        )?;
    }
    r.chunk(b"data: [DONE]\n\n")?;
    r.finish()
}

fn ollama(
    s: &Shared,
    c: &Call,
    request: &Value,
    chat: bool,
    w: &mut TcpStream,
) -> std::io::Result<()> {
    // Ollama streams unless told not to.
    let stream = request.get("stream").and_then(Value::as_bool) != Some(false);
    let thinks = request.get("think").and_then(Value::as_bool) == Some(true);
    let created = "2026-01-01T00:00:00.000000Z";
    let piece_of = |content: &str, thinking: Option<&str>| {
        if chat {
            let mut m = json!({"role": "assistant", "content": content});
            if let Some(t) = thinking {
                m["thinking"] = json!(t);
            }
            json!({"model": c.model, "created_at": created, "message": m, "done": false})
        } else {
            let mut v = json!({"model": c.model, "created_at": created, "response": content, "done": false});
            if let Some(t) = thinking {
                v["thinking"] = json!(t);
            }
            v
        }
    };
    let done = |mut v: Value| {
        v["done"] = json!(true);
        v["done_reason"] = json!("stop");
        v["total_duration"] = json!(1_000_000 * (c.input_tokens + c.output_tokens));
        v["load_duration"] = json!(1_000_000);
        v["prompt_eval_count"] = json!(c.input_tokens);
        v["prompt_eval_duration"] = json!(100_000 * c.input_tokens);
        v["eval_count"] = json!(c.output_tokens);
        v["eval_duration"] = json!(1_000_000 * c.output_tokens);
        v
    };
    if !stream {
        let whole = piece_of(&c.text, thinks.then_some(c.thinking.as_str()));
        let body = done(whole);
        return send_whole(s, w, body);
    }
    let mut r = http::Response::start(
        w,
        200,
        &[("content-type".into(), "application/x-ndjson".into())],
    )?;
    let line = |r: &mut http::Response<'_>, v: Value| -> std::io::Result<()> {
        r.chunk(format!("{v}\n").as_bytes())?;
        std::thread::sleep(s.pause);
        Ok(())
    };
    if thinks {
        for piece in pieces(&c.thinking) {
            line(&mut r, piece_of("", Some(&piece)))?;
        }
    }
    for piece in c.pieces() {
        line(&mut r, piece_of(&piece, None))?;
    }
    line(&mut r, done(piece_of("", None)))?;
    r.finish()
}

fn google(
    s: &Shared,
    c: &Call,
    route: &str,
    sse_stream: bool,
    w: &mut TcpStream,
) -> std::io::Result<()> {
    let model = route
        .split("/models/")
        .nth(1)
        .and_then(|m| m.split(':').next())
        .unwrap_or("stand-in")
        .to_owned();
    let usage = json!({"promptTokenCount": c.input_tokens, "candidatesTokenCount": c.output_tokens,
        "totalTokenCount": c.input_tokens + c.output_tokens});
    let candidate = |text: &str, finish: Option<&str>| {
        let mut cand = json!({"content": {"parts": [{"text": text}], "role": "model"}, "index": 0});
        if let Some(f) = finish {
            cand["finishReason"] = json!(f);
        }
        cand
    };
    if !route.contains(":streamGenerateContent") {
        let body = json!({"candidates": [candidate(&c.text, Some("STOP"))], "usageMetadata": usage,
            "modelVersion": model, "responseId": format!("standin{:016x}", c.key)});
        return send_whole(s, w, body);
    }
    let parts = c.pieces();
    let last = parts.len() - 1;
    if sse_stream {
        let mut r = event_stream(w)?;
        for (i, piece) in parts.iter().enumerate() {
            let mut v = json!({"candidates": [candidate(piece, (i == last).then_some("STOP"))],
                "modelVersion": model});
            if i == last {
                v["usageMetadata"] = usage.clone();
            }
            sse(&mut r, None, &v, s.pause)?;
        }
        return r.finish();
    }
    // Without alt=sse Gemini streams one JSON array.
    let items: Vec<Value> = parts
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let mut v = json!({"candidates": [candidate(piece, (i == last).then_some("STOP"))],
                "modelVersion": model});
            if i == last {
                v["usageMetadata"] = usage.clone();
            }
            v
        })
        .collect();
    http::respond(
        w,
        200,
        "application/json",
        Value::Array(items).to_string().as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_follow_the_asked_format() {
        let opts = "Should we graze?\n\nAnswer with exactly one of: graze, rest, move.";
        for k in 0..20 {
            let r = reply(k, opts);
            assert!(["graze", "rest", "move"].contains(&r.as_str()), "{r}");
        }
        let n = "How many?\n\nAnswer with one number between 0 and 10.";
        for k in 0..20 {
            let v: f64 = reply(k, n).parse().unwrap();
            assert!((0.0..=10.0).contains(&v) && v.fract() == 0.0);
        }
        let j: Value = serde_json::from_str(&reply(
            3,
            "Answer with one JSON object with these keys: mood, plan.",
        ))
        .unwrap();
        assert!(j["mood"].is_u64() && j["plan"].is_u64());
        // Varied, and the same for the same key.
        let a = reply(1, "hello");
        assert_eq!(a, reply(1, "hello"));
        assert!((2..30).any(|k| reply(k, "hello") != a));
    }

    #[test]
    fn probabilities_sum_to_one_and_follow_the_key() {
        let p = probabilities(7, 4);
        assert_eq!(p.len(), 4);
        assert!((p.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert_eq!(p, probabilities(7, 4));
        assert_ne!(p, probabilities(8, 4));
    }

    #[test]
    fn pieces_join_to_the_text() {
        let t = "One two three four five six seven.";
        assert_eq!(pieces(t).concat(), t);
        assert_eq!(pieces(t).len(), 3);
        assert_eq!(pieces("x"), vec!["x".to_owned()]);
    }
}
