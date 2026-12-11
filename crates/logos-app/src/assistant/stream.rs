//! Streamed provider replies: Anthropic's and OpenAI's server-sent events and
//! Ollama's lines of JSON, read as they arrive. Each piece of text goes to the chat at once; at
//! the end the pieces are put together as the provider's whole reply and read by the same parser
//! as a reply that isn't streamed, so the stored conversation is the same either way.

use std::collections::BTreeMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::{ProviderReply, Stop, parse_anthropic_reply, parse_ollama_reply, parse_openai_reply};

/// A reply with no bytes for this long is given up. A whole reply has no time limit: a long
/// reply (128K tokens) takes many minutes, and it keeps sending.
pub const IDLE_LIMIT: Duration = Duration::from_secs(120);

/// How often the reading loop looks at Stop while no bytes come.
const POLL: Duration = Duration::from_millis(100);

/// Where a streamed reply's text goes as it arrives, and the flag Stop sets.
pub struct Sink<'a> {
    /// Set by Stop: reading ends, and the reply so far is kept.
    pub cancel: &'a AtomicBool,
    /// Gets each piece of text as it arrives, and "" now and then while none does (so text
    /// held back for a moment can be shown).
    pub text: &'a dyn Fn(&str),
}

/// How a reply's bytes are cut into units for a decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    /// Server-sent events: each event's `data`.
    Sse,
    /// Newline-delimited JSON: each line.
    Lines,
    /// The whole body as one unit (a server that answered with plain JSON).
    Whole,
}

/// Cuts bytes, in pieces of any size, into units. Lines are cut at `\n` before the bytes are
/// read as UTF-8, so a character split between two pieces stays whole.
pub struct Framer {
    framing: Framing,
    buf: Vec<u8>,
    /// Where the search for the next `\n` goes on from.
    scanned: usize,
    /// The current server-sent event's `data` lines.
    data: Vec<String>,
}

impl Framer {
    pub fn new(framing: Framing) -> Framer {
        Framer {
            framing,
            buf: Vec::new(),
            scanned: 0,
            data: Vec::new(),
        }
    }

    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        if self.framing == Framing::Whole {
            return out;
        }
        while let Some(i) = self.buf[self.scanned..].iter().position(|&b| b == b'\n') {
            let end = self.scanned + i;
            let mut line: Vec<u8> = self.buf.drain(..=end).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            self.scanned = 0;
            self.line(String::from_utf8_lossy(&line).into_owned(), &mut out);
        }
        self.scanned = self.buf.len();
        out
    }

    /// The units left when the body ends.
    pub fn finish(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        let rest = String::from_utf8_lossy(&std::mem::take(&mut self.buf)).into_owned();
        self.scanned = 0;
        match self.framing {
            Framing::Whole => {
                if !rest.trim().is_empty() {
                    out.push(rest);
                }
            }
            _ => {
                let rest = rest.trim_end_matches('\r').to_owned();
                if !rest.is_empty() {
                    self.line(rest, &mut out);
                }
                self.line(String::new(), &mut out);
            }
        }
        out
    }

    fn line(&mut self, line: String, out: &mut Vec<String>) {
        match self.framing {
            Framing::Lines => {
                if !line.trim().is_empty() {
                    out.push(line);
                }
            }
            Framing::Sse => {
                if line.is_empty() {
                    if !self.data.is_empty() {
                        out.push(self.data.join("\n"));
                        self.data.clear();
                    }
                } else if let Some(d) = line.strip_prefix("data:") {
                    self.data.push(d.strip_prefix(' ').unwrap_or(d).to_owned());
                }
                // `event:`, `id:`, `retry:` and comments aren't needed: each event's data
                // names its type.
            }
            Framing::Whole => {}
        }
    }
}

/// Reads one provider's units into a reply.
pub trait Decoder {
    /// One unit: the text it adds to the reply, or the provider's error.
    fn take(&mut self, data: &str) -> Result<String, String>;
    /// Whether the provider said the reply is complete.
    fn ended(&self) -> bool;
    /// Whether any of the reply has come (text or a tool call).
    fn started(&self) -> bool;
    /// The reply so far, read by the non-streamed parser.
    fn reply(&self) -> Result<ProviderReply, String>;
}

fn parse(data: &str) -> Option<Value> {
    serde_json::from_str(data).ok()
}

/// An error's message in a provider's event or line.
fn error_of(v: &Value) -> Option<String> {
    let e = v.get("error")?;
    e.get("message")
        .and_then(Value::as_str)
        .or_else(|| e.as_str())
        .or_else(|| e.get("type").and_then(Value::as_str))
        .map(str::to_owned)
        .or_else(|| Some(e.to_string()))
}

/// Anthropic's Messages stream: `content_block_start`, `content_block_delta` (text, or a tool
/// call's input as pieces of JSON), `message_delta` (the stop reason), `message_stop`, `error`.
#[derive(Default)]
pub struct AnthropicStream {
    /// Content blocks by index, with a tool call's input JSON so far.
    blocks: BTreeMap<u64, (Value, String)>,
    stop: Option<String>,
    ended: bool,
    any_text: bool,
}

impl Decoder for AnthropicStream {
    fn take(&mut self, data: &str) -> Result<String, String> {
        let Some(v) = parse(data) else {
            return Ok(String::new());
        };
        let index = v.get("index").and_then(Value::as_u64).unwrap_or(0);
        match v.get("type").and_then(Value::as_str) {
            Some("content_block_start") => {
                let block = v.get("content_block").cloned().unwrap_or_else(|| json!({}));
                let first = block
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                self.blocks.insert(index, (block, String::new()));
                if !first.is_empty() {
                    return Ok(self.text_piece(index, &first, true));
                }
            }
            Some("content_block_delta") => {
                let delta = v.get("delta").cloned().unwrap_or(Value::Null);
                match delta.get("type").and_then(Value::as_str) {
                    Some("text_delta") => {
                        let t = delta.get("text").and_then(Value::as_str).unwrap_or("");
                        return Ok(self.text_piece(index, t, false));
                    }
                    Some("input_json_delta") => {
                        let piece = delta
                            .get("partial_json")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        self.blocks
                            .entry(index)
                            .or_insert_with(|| (json!({ "type": "tool_use" }), String::new()))
                            .1
                            .push_str(piece);
                    }
                    // Thinking, signatures and citations aren't shown or stored.
                    _ => {}
                }
            }
            Some("message_delta") => {
                if let Some(r) = v.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    self.stop = Some(r.to_owned());
                }
            }
            Some("message_stop") => self.ended = true,
            Some("error") => return Err(error_of(&v).unwrap_or_else(|| data.to_owned())),
            _ => {}
        }
        Ok(String::new())
    }

    fn ended(&self) -> bool {
        self.ended
    }

    fn started(&self) -> bool {
        !self.blocks.is_empty()
    }

    fn reply(&self) -> Result<ProviderReply, String> {
        let content: Vec<Value> = self
            .blocks
            .values()
            .map(|(block, input)| {
                let mut b = block.clone();
                if b.get("type").and_then(Value::as_str) == Some("tool_use") {
                    if !input.trim().is_empty() {
                        b["input"] = serde_json::from_str(input)
                            .unwrap_or_else(|_| Value::Object(Map::new()));
                    } else if b.get("input").is_none() {
                        b["input"] = json!({});
                    }
                }
                b
            })
            .collect();
        parse_anthropic_reply(&json!({ "content": content, "stop_reason": self.stop }))
    }
}

impl AnthropicStream {
    /// Adds text to block `index` and returns what the chat shows: a second text block starts
    /// on a new line, as the whole reply joins them.
    fn text_piece(&mut self, index: u64, t: &str, started: bool) -> String {
        let entry = self
            .blocks
            .entry(index)
            .or_insert_with(|| (json!({ "type": "text", "text": "" }), String::new()));
        let had = if started {
            ""
        } else {
            entry.0.get("text").and_then(Value::as_str).unwrap_or("")
        }
        .to_owned();
        if !started {
            entry.0["text"] = json!(format!("{had}{t}"));
        }
        if t.is_empty() {
            return String::new();
        }
        let piece = if had.is_empty() && self.any_text {
            format!("\n{t}")
        } else {
            t.to_owned()
        };
        self.any_text = true;
        piece
    }
}

/// OpenAI's Chat Completions stream: `choices[0].delta` with `content` and `tool_calls` (each
/// call's `id` and name first, its `arguments` in pieces, by `index`), `finish_reason`, then
/// `[DONE]`.
#[derive(Default)]
pub struct OpenAiStream {
    text: String,
    /// Tool calls by index: id, name, arguments so far.
    calls: BTreeMap<u64, (String, String, String)>,
    finish: Option<String>,
    done: bool,
}

impl Decoder for OpenAiStream {
    fn take(&mut self, data: &str) -> Result<String, String> {
        if data.trim() == "[DONE]" {
            self.done = true;
            return Ok(String::new());
        }
        let Some(v) = parse(data) else {
            return Ok(String::new());
        };
        if let Some(e) = error_of(&v) {
            return Err(e);
        }
        let Some(choice) = v.pointer("/choices/0") else {
            return Ok(String::new());
        };
        // `delta` while streaming; some servers send a last chunk with the whole `message`.
        let delta = choice
            .get("delta")
            .or_else(|| choice.get("message"))
            .cloned()
            .unwrap_or(Value::Null);
        for (k, tc) in delta
            .get("tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let index = tc.get("index").and_then(Value::as_u64).unwrap_or(k as u64);
            let entry = self.calls.entry(index).or_default();
            if let Some(id) = tc.get("id").and_then(Value::as_str)
                && entry.0.is_empty()
            {
                entry.0 = id.to_owned();
            }
            if let Some(name) = tc.pointer("/function/name").and_then(Value::as_str)
                && entry.1.is_empty()
            {
                entry.1 = name.to_owned();
            }
            match tc.pointer("/function/arguments") {
                Some(Value::String(a)) => entry.2.push_str(a),
                Some(Value::Null) | None => {}
                Some(other) => entry.2.push_str(&other.to_string()),
            }
        }
        if let Some(r) = choice.get("finish_reason").and_then(Value::as_str) {
            self.finish = Some(r.to_owned());
        }
        let t = delta.get("content").and_then(Value::as_str).unwrap_or("");
        self.text.push_str(t);
        Ok(t.to_owned())
    }

    /// The reply is whole once its `finish_reason` came; `[DONE]` may be lost with the
    /// connection.
    fn ended(&self) -> bool {
        self.done || self.finish.is_some()
    }

    fn started(&self) -> bool {
        !self.text.is_empty() || !self.calls.is_empty()
    }

    fn reply(&self) -> Result<ProviderReply, String> {
        let mut message = json!({ "content": self.text });
        if !self.calls.is_empty() {
            let calls: Vec<Value> = self
                .calls
                .values()
                .map(|(id, name, args)| {
                    let mut c = json!({
                        "type": "function",
                        "function": { "name": name, "arguments": if args.trim().is_empty() { "{}" } else { args.as_str() } },
                    });
                    if !id.is_empty() {
                        c["id"] = json!(id);
                    }
                    c
                })
                .collect();
            message["tool_calls"] = json!(calls);
        }
        parse_openai_reply(&json!({
            "choices": [{ "message": message, "finish_reason": self.finish }],
        }))
    }
}

/// Ollama's `/api/chat` stream: one JSON object per line, each with a piece of
/// `message.content` (and whole `message.tool_calls`), the last with `done: true` and
/// `done_reason`.
#[derive(Default)]
pub struct OllamaStream {
    text: String,
    calls: Vec<Value>,
    stop: Option<String>,
    done: bool,
}

impl Decoder for OllamaStream {
    fn take(&mut self, data: &str) -> Result<String, String> {
        let Some(v) = parse(data) else {
            return Ok(String::new());
        };
        if let Some(e) = v.get("error").and_then(Value::as_str) {
            return Err(e.to_owned());
        }
        if let Some(calls) = v.pointer("/message/tool_calls").and_then(Value::as_array) {
            self.calls.extend(calls.iter().cloned());
        }
        if let Some(r) = v.get("done_reason").and_then(Value::as_str) {
            self.stop = Some(r.to_owned());
        }
        if v.get("done").and_then(Value::as_bool) == Some(true) {
            self.done = true;
        }
        let t = v
            .pointer("/message/content")
            .and_then(Value::as_str)
            .unwrap_or("");
        self.text.push_str(t);
        Ok(t.to_owned())
    }

    fn ended(&self) -> bool {
        self.done
    }

    fn started(&self) -> bool {
        !self.text.is_empty() || !self.calls.is_empty()
    }

    fn reply(&self) -> Result<ProviderReply, String> {
        parse_ollama_reply(&json!({
            "message": { "content": self.text, "tool_calls": self.calls },
            "done_reason": self.stop,
        }))
    }
}

/// A whole JSON reply, from a server that didn't stream, read by the provider's own parser.
pub struct WholeReply {
    parse: fn(&Value) -> Result<ProviderReply, String>,
    value: Option<Value>,
}

impl WholeReply {
    pub fn new(parse: fn(&Value) -> Result<ProviderReply, String>) -> WholeReply {
        WholeReply { parse, value: None }
    }
}

impl Decoder for WholeReply {
    fn take(&mut self, data: &str) -> Result<String, String> {
        let v: Value =
            serde_json::from_str(data).map_err(|e| format!("response parse failed: {e}"))?;
        let text = (self.parse)(&v)?.text;
        self.value = Some(v);
        Ok(text)
    }

    fn ended(&self) -> bool {
        self.value.is_some()
    }

    fn started(&self) -> bool {
        self.value.is_some()
    }

    fn reply(&self) -> Result<ProviderReply, String> {
        match &self.value {
            Some(v) => (self.parse)(v),
            None => Ok(ProviderReply::default()),
        }
    }
}

enum Chunk {
    Bytes(Vec<u8>),
    End,
    Failed(String),
}

/// Reads a reply's body as it arrives, giving its text to `sink`, until the provider says it is
/// complete. Stop keeps the reply so far (`Stop::Stopped`). A provider's error, a broken
/// connection or `idle` without bytes keeps the reply so far with `Stop::Failed` once any of it
/// came, and is an error before.
///
/// The body is read on a thread of its own, so Stop and the idle limit act while a read waits;
/// a read that never returns leaves that thread waiting on the dead connection.
pub fn read_reply<R: Read + Send + 'static>(
    who: &str,
    body: R,
    framing: Framing,
    decoder: &mut dyn Decoder,
    sink: &Sink,
    idle: Duration,
) -> Result<ProviderReply, String> {
    let (tx, rx) = mpsc::sync_channel::<Chunk>(64);
    std::thread::Builder::new()
        .name("logos-reply".into())
        .spawn(move || {
            let mut body = body;
            let mut buf = vec![0u8; 16 * 1024];
            loop {
                let chunk = match body.read(&mut buf) {
                    Ok(0) => Chunk::End,
                    Ok(n) => Chunk::Bytes(buf[..n].to_vec()),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => Chunk::Failed(e.to_string()),
                };
                let last = !matches!(chunk, Chunk::Bytes(_));
                if tx.send(chunk).is_err() || last {
                    break;
                }
            }
        })
        .map_err(|e| format!("{who}: the reply couldn't be read ({e})"))?;

    let mut framer = Framer::new(framing);
    let mut last = Instant::now();
    let feed = |units: Vec<String>, decoder: &mut dyn Decoder| -> Result<(), String> {
        for u in units {
            let t = decoder.take(&u)?;
            if !t.is_empty() {
                (sink.text)(&t);
            }
        }
        Ok(())
    };
    let broke: Option<String> = loop {
        if sink.cancel.load(Ordering::SeqCst) {
            let mut r = decoder.reply()?;
            r.stop = Stop::Stopped;
            return Ok(r);
        }
        match rx.recv_timeout(POLL) {
            Ok(Chunk::Bytes(b)) => {
                last = Instant::now();
                if let Err(e) = feed(framer.push(&b), &mut *decoder) {
                    break Some(format!("{who} ended the reply with an error: {e}"));
                }
                // Text held back can show while only a tool call's input comes.
                (sink.text)("");
                if decoder.ended() {
                    break None;
                }
            }
            Ok(Chunk::End) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Err(e) = feed(framer.finish(), &mut *decoder) {
                    break Some(format!("{who} ended the reply with an error: {e}"));
                }
                break (!decoder.ended())
                    .then(|| format!("{who} closed the connection before the reply was complete"));
            }
            Ok(Chunk::Failed(e)) => {
                break Some(format!("the connection to {who} failed: {e}"));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if last.elapsed() >= idle {
                    break Some(format!(
                        "{who} sent nothing for {} seconds, so the reply was given up",
                        idle.as_secs()
                    ));
                }
                (sink.text)("");
            }
        }
    };
    match broke {
        None => decoder.reply(),
        Some(why) if decoder.started() => {
            let mut r = decoder.reply()?;
            r.stop = Stop::Failed(why);
            Ok(r)
        }
        Some(why) => Err(why),
    }
}

#[cfg(test)]
mod tests;
