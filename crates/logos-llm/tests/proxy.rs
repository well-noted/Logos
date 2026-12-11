//! The recording proxy against a fake provider on 127.0.0.1: recording, streams, the
//! forward-proxy form, secrets, replay and mismatches.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use logos_llm::{Mode, Options, Provider, Proxy, ReasoningStatus, Secrets, Store, Upstreams};
use serde_json::{Value, json};

const KEY: &str = "sk-ant-test-0123456789";

/// Requests the fake provider got: path, headers and body.
type Got = Arc<Mutex<Vec<(String, Vec<(String, String)>, String)>>>;

/// A fake provider: answers Anthropic's and OpenAI's paths with JSON, Ollama's `/api/chat`
/// with a stream of JSON lines, and records the requests it got.
struct Fake {
    url: String,
    got: Got,
}

fn fake() -> Fake {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let got = Arc::new(Mutex::new(Vec::new()));
    let g = got.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let g = g.clone();
            std::thread::spawn(move || serve_fake(s, &g));
        }
    });
    Fake { url, got }
}

fn serve_fake(s: TcpStream, got: &Got) {
    let mut r = BufReader::new(s.try_clone().unwrap());
    let mut w = s;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let path = line.split_whitespace().nth(1).unwrap_or("").to_owned();
        let mut headers = Vec::new();
        let mut len = 0;
        loop {
            let mut h = String::new();
            r.read_line(&mut h).unwrap();
            let h = h.trim_end().to_owned();
            if h.is_empty() {
                break;
            }
            let (k, v) = h.split_once(':').unwrap();
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().unwrap();
            }
            headers.push((k.to_ascii_lowercase(), v.trim().to_owned()));
        }
        let mut body = vec![0; len];
        r.read_exact(&mut body).unwrap();
        let body = String::from_utf8(body).unwrap();
        got.lock()
            .unwrap()
            .push((path.clone(), headers, body.clone()));
        if path.ends_with("/api/chat") {
            let parts = [
                r#"{"message":{"thinking":"Grass is ","content":""}}"#,
                r#"{"message":{"thinking":"scarce.","content":""}}"#,
                r#"{"message":{"content":"ACTION: KEEP"}}"#,
                r#"{"message":{"content":""},"done":true,"prompt_eval_count":20,"eval_count":12}"#,
            ];
            write!(w, "HTTP/1.1 200 OK\r\ncontent-type: application/x-ndjson\r\ntransfer-encoding: chunked\r\n\r\n").unwrap();
            for p in parts {
                let d = format!("{p}\n");
                write!(w, "{:x}\r\n{d}\r\n", d.len()).unwrap();
                w.flush().unwrap();
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            write!(w, "0\r\n\r\n").unwrap();
        } else {
            let req: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let out = if path.ends_with("/v1/messages") {
                json!({"type": "message", "model": req["model"], "content": [
                    {"type": "text", "text": format!("echo {}", req["messages"][0]["content"].as_str().unwrap_or(""))}],
                    "usage": {"input_tokens": 10, "output_tokens": 5}})
            } else {
                json!({"choices": [{"message": {"content": "ACTION: ADD"}}], "usage": {"prompt_tokens": 3, "completion_tokens": 4}})
            };
            let d = out.to_string();
            write!(w, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{d}", d.len()).unwrap();
        }
        w.flush().unwrap();
    }
}

fn proxy(mode: Mode, upstream: &str) -> Proxy {
    Proxy::start(Options {
        mode,
        upstreams: Upstreams {
            anthropic: upstream.into(),
            openai: format!("{upstream}/v1"),
            google: upstream.into(),
            typesafe: upstream.into(),
            microsoft: String::new(),
        },
        secrets: Secrets::new([("ANTHROPIC_API_KEY".to_owned(), KEY.to_owned())]),
        hooks: None,
        keys: None,
    })
    .unwrap()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into()
}

fn anthropic(p: &Proxy, content: &str) -> (u16, Value) {
    let mut r = agent()
        .post(&format!("{}/anthropic/v1/messages", p.url()))
        .header("x-api-key", KEY)
        .header("anthropic-version", "2023-06-01")
        .header("x-logos-tag", "agent=2; step=7")
        .header("content-type", "application/json")
        .send(
            json!({"model": "claude-sonnet-4-6", "max_tokens": 50,
            "messages": [{"role": "user", "content": content}]})
            .to_string(),
        )
        .unwrap();
    let status = r.status().as_u16();
    (
        status,
        serde_json::from_str(&r.body_mut().read_to_string().unwrap()).unwrap(),
    )
}

#[test]
fn records_calls_with_their_run() {
    let f = fake();
    let p = proxy(Mode::Record, &f.url);
    p.begin_run(3, None);
    let (status, body) = anthropic(&p, "hello");
    assert_eq!(status, 200);
    assert_eq!(body["content"][0]["text"], "echo hello");
    let (_, body) = anthropic(&p, "again");
    assert_eq!(body["content"][0]["text"], "echo again");
    let calls = p.end_run();
    assert_eq!(calls.run, 3);
    assert!(calls.mismatch.is_none());
    assert_eq!(calls.calls.len(), 2);
    let c = &calls.calls[0];
    assert_eq!((c.run, c.seq, c.provider), (3, 1, Provider::Anthropic));
    assert_eq!(c.path, "/v1/messages");
    assert_eq!(c.model.as_deref(), Some("claude-sonnet-4-6"));
    assert_eq!(c.text.as_deref(), Some("echo hello"));
    assert_eq!((c.tokens.input, c.tokens.output), (Some(10), Some(5)));
    assert_eq!(c.reasoning.status, ReasoningStatus::NotProvided);
    assert_eq!(
        (c.agent.as_deref(), c.step.as_deref()),
        (Some("2"), Some("7"))
    );
    assert_eq!(
        c.request_headers
            .get("anthropic-version")
            .map(String::as_str),
        Some("2023-06-01")
    );
    // The provider got the key and not the tag; the record has neither.
    let got = f.got.lock().unwrap().clone();
    assert!(got[0].1.iter().any(|(k, v)| k == "x-api-key" && v == KEY));
    assert!(!got[0].1.iter().any(|(k, _)| k == "x-logos-tag"));
    let stored = serde_json::to_string(&calls.calls).unwrap();
    assert!(!stored.contains(KEY));
    assert!(!stored.contains("x-api-key"));
    // Calls after the run are outside any run.
    anthropic(&p, "later");
    assert_eq!(p.end_run().calls[0].run, 0);
}

#[test]
fn records_ollama_streams_through_the_forward_proxy() {
    let f = fake();
    let p = proxy(Mode::Record, "http://unused.invalid");
    p.begin_run(1, None);
    // As a client with HTTP_PROXY set sends it: the whole URL in the request line.
    let addr = p.addr();
    let mut s = TcpStream::connect(addr).unwrap();
    let body =
        json!({"model": "gemma4", "stream": true, "messages": [{"role": "user", "content": "x"}]})
            .to_string();
    write!(s, "POST {}/api/chat HTTP/1.1\r\nhost: x\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", f.url, body.len()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    assert!(out.starts_with("HTTP/1.1 200"));
    assert!(out.contains("ACTION: KEEP"));
    let calls = p.end_run().calls;
    let c = &calls[0];
    assert_eq!(c.provider, Provider::Ollama);
    assert_eq!(c.upstream, f.url);
    assert_eq!(c.text.as_deref(), Some("ACTION: KEEP"));
    assert_eq!(c.reasoning.status, ReasoningStatus::Returned);
    assert_eq!(c.reasoning.text.as_deref(), Some("Grass is scarce."));
    assert_eq!((c.tokens.input, c.tokens.output), (Some(20), Some(12)));
    // Through the proxy to itself: a base-URL request sent via HTTP_PROXY is recorded once.
    p.begin_run(2, None);
    let mut s = TcpStream::connect(addr).unwrap();
    let body = json!({"model": "m", "messages": [{"role": "user", "content": "x"}]}).to_string();
    write!(s, "POST {}/openai/v1/chat/completions HTTP/1.1\r\nhost: x\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", p.url(), body.len()).unwrap();
    s.read_to_string(&mut String::new()).unwrap();
    let again = p.end_run().calls;
    assert_eq!(again.len(), 1, "{again:?}");
    assert_eq!(again[0].path, "/chat/completions");
    // An address of the bridge's own, through /forward/.
    p.begin_run(3, None);
    let fwd = f.url.replacen("http://", "/forward/http/", 1);
    let mut s = TcpStream::connect(addr).unwrap();
    write!(s, "POST {fwd}/api/chat HTTP/1.1\r\nhost: x\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
    s.read_to_string(&mut String::new()).unwrap();
    let forwarded = p.end_run().calls;
    assert_eq!(forwarded[0].upstream, f.url);
    assert_eq!(forwarded[0].provider, Provider::Ollama);
    // Each line arrived on its own, and the chunks join to the body.
    let chunks = c.stream.as_ref().unwrap();
    assert_eq!(chunks.len(), 4);
    assert_eq!(
        chunks.iter().map(|c| c.data.as_str()).collect::<String>(),
        c.response
    );
    assert!(chunks.windows(2).all(|w| w[0].ms <= w[1].ms));
}

#[test]
fn replays_calls_made_together_in_any_order() {
    let f = fake();
    let rec = proxy(Mode::Record, &f.url);
    rec.begin_run(1, None);
    for c in ["one", "two", "three"] {
        anthropic(&rec, c);
    }
    let recorded = rec.end_run().calls;
    // Requests sent together, as NetLogo's llm:chat-all sends them: each one's answer.
    let together = |p: &Proxy, contents: &[&str]| -> Vec<(u16, Value)> {
        std::thread::scope(|scope| {
            let sent: Vec<_> = contents
                .iter()
                .map(|c| scope.spawn(move || anthropic(p, c)))
                .collect();
            sent.into_iter().map(|h| h.join().unwrap()).collect()
        })
    };

    // Sent together, they arrive in any order, and each is answered by its own request.
    let rep = proxy(Mode::Replay, "http://unreachable.invalid");
    for _ in 0..3 {
        rep.begin_run(1, Some(recorded.clone()));
        let answers = together(&rep, &["three", "one", "two"]);
        for (a, c) in answers.iter().zip(["three", "one", "two"]) {
            assert_eq!(a.1["content"][0]["text"], format!("echo {c}"));
        }
        let r = rep.end_run();
        assert!(r.mismatch.is_none(), "{:?}", r.mismatch);
        assert_eq!(r.calls.len(), 3);
    }

    // The same request asked twice in turn is answered in turn, by position, also when the
    // answers differ (one agent asking twice, or the native engine).
    let first = recorded[0].clone();
    let mut later = first.clone();
    later.response = later.response.replace("echo one", "echo later");
    later.started = shifted(&first.started, first.elapsed_ms + 1000.0);
    rep.begin_run(1, Some(vec![first.clone(), later.clone()]));
    assert_eq!(anthropic(&rep, "one").1["content"][0]["text"], "echo one");
    assert_eq!(anthropic(&rep, "one").1["content"][0]["text"], "echo later");
    assert!(rep.end_run().mismatch.is_none());

    // Recorded in flight together, they can't be told apart even in their recorded order: in
    // a batch the answers go to callers in arrival order, which is random.
    let mut overlapping = later.clone();
    overlapping.started = first.started.clone();
    overlapping.elapsed_ms = first.elapsed_ms + 1000.0;
    rep.begin_run(1, Some(vec![first.clone(), overlapping]));
    let (status, body) = anthropic(&rep, "one");
    assert_eq!(status, 409);
    let message = body["error"]["message"].as_str().unwrap();
    assert!(
        message.contains(
            "are the same request with different answers, and were in flight at the same time"
        ),
        "{message}"
    );
    rep.end_run();

    // Nor once the calls come out of order.
    rep.begin_run(
        1,
        Some(vec![recorded[1].clone(), first.clone(), later.clone()]),
    );
    let (status, body) = anthropic(&rep, "one");
    assert_eq!(status, 409);
    let message = body["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("and this one came out of order"),
        "{message}"
    );
    rep.end_run();

    // The same answers are no question, whichever comes first.
    rep.begin_run(
        1,
        Some(vec![recorded[1].clone(), first.clone(), first.clone()]),
    );
    together(&rep, &["one", "two"]);
    anthropic(&rep, "one");
    assert!(rep.end_run().mismatch.is_none());

    // A call that differs from its recording stops the replay at its position, even when the
    // same request was recorded later on (two agents asking the same): no call comes to fill
    // its place.
    let mut edited = first.clone();
    edited.request["messages"][0]["content"] = json!("edited");
    rep.begin_run(1, Some(vec![edited, later]));
    let (status, _) = anthropic(&rep, "one");
    assert_eq!(status, 409);
    let m = rep.end_run().mismatch.unwrap();
    assert_eq!(m.seq, 1);
    assert_eq!(
        m.expected.unwrap()["body"]["messages"][0]["content"],
        "edited"
    );

    // A replay that leaves recorded calls unanswered is a mismatch.
    rep.begin_run(1, Some(recorded));
    together(&rep, &["two", "one"]);
    let m = rep.end_run().mismatch.unwrap();
    assert!(m.got.is_none());
    assert_eq!(
        m.expected.unwrap()["body"]["messages"][0]["content"],
        "three"
    );
}

#[test]
fn replays_and_stops_on_a_different_request() {
    let f = fake();
    let rec = proxy(Mode::Record, &f.url);
    rec.begin_run(1, None);
    anthropic(&rec, "one");
    anthropic(&rec, "two");
    let recorded = rec.end_run().calls;
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(1, &recorded).unwrap();
    let before = f.got.lock().unwrap().len();

    // The same requests: answered from the recording, nothing reaches the provider.
    let rep = proxy(Mode::Replay, "http://unreachable.invalid");
    rep.begin_run(1, Some(store.load(1).unwrap()));
    assert_eq!(anthropic(&rep, "one").1["content"][0]["text"], "echo one");
    assert_eq!(anthropic(&rep, "two").1["content"][0]["text"], "echo two");
    let r = rep.end_run();
    assert!(r.mismatch.is_none(), "{:?}", r.mismatch);
    assert!(r.calls.iter().all(|c| c.replayed));
    assert_eq!(f.got.lock().unwrap().len(), before);

    // A different second request stops the replay and shows both.
    rep.begin_run(1, Some(store.load(1).unwrap()));
    anthropic(&rep, "one");
    let (status, body) = anthropic(&rep, "changed");
    assert_eq!(status, 409);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("doesn't match")
    );
    assert!(rep.mismatched());
    let m = rep.end_run().mismatch.unwrap();
    assert_eq!(m.seq, 2);
    assert_eq!(m.expected.unwrap()["body"]["messages"][0]["content"], "two");
    assert_eq!(m.got.unwrap()["body"]["messages"][0]["content"], "changed");

    // Fewer calls than recorded is a mismatch too.
    rep.begin_run(1, Some(store.load(1).unwrap()));
    anthropic(&rep, "one");
    let m = rep.end_run().mismatch.unwrap();
    assert!(m.got.is_none() && m.seq == 2);

    // Outside a recorded run, and through a CONNECT tunnel, nothing goes out.
    let (status, _) = anthropic(&rep, "one");
    assert_eq!(status, 409);
    let mut s = TcpStream::connect(rep.addr()).unwrap();
    write!(s, "CONNECT api.anthropic.com:443 HTTP/1.1\r\nhost: api.anthropic.com:443\r\nconnection: close\r\n\r\n").unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    assert!(out.starts_with("HTTP/1.1 403"));
    assert_eq!(f.got.lock().unwrap().len(), before);
}

#[test]
fn environment_for_the_bridge() {
    let rec = proxy(Mode::Record, "http://x");
    let env = rec.env();
    let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    assert_eq!(
        get("ANTHROPIC_BASE_URL"),
        Some(format!("{}/anthropic", rec.url()))
    );
    assert_eq!(
        get("OPENAI_BASE_URL"),
        Some(format!("{}/openai/v1", rec.url()))
    );
    assert_eq!(get("NO_PROXY").as_deref(), Some(""));
    assert!(get("HTTPS_PROXY").is_none());
    let rep = proxy(Mode::Replay, "http://x");
    assert_eq!(
        rep.env()
            .iter()
            .find(|(n, _)| n == "HTTPS_PROXY")
            .map(|(_, v)| v.clone()),
        Some(rep.url())
    );
    // Base URLs already set become the upstreams.
    let u = Upstreams::from_env(&[("OPENAI_BASE_URL".into(), "http://gateway/v1/".into())]);
    assert_eq!(u.openai, "http://gateway/v1");
}

struct OneKey(String);

impl logos_llm::KeySource for OneKey {
    fn key(&self, name: &str, upstream: &str) -> Option<String> {
        (name == "ANTHROPIC_API_KEY" && upstream == self.0).then(|| KEY.to_owned())
    }
}

/// a placeholder becomes the real key only for its own provider, and the record never
/// holds the key.
#[test]
fn puts_keys_in_for_their_provider_only() {
    let f = fake();
    let p = Proxy::start(Options {
        mode: Mode::Record,
        upstreams: Upstreams {
            anthropic: f.url.clone(),
            ..Upstreams::default()
        },
        secrets: Secrets::new([("ANTHROPIC_API_KEY".to_owned(), KEY.to_owned())]),
        hooks: None,
        keys: Some(std::sync::Arc::new(OneKey(f.url.clone()))),
    })
    .unwrap();
    let placeholder = format!("{}ANTHROPIC_API_KEY", logos_llm::KEY_PLACEHOLDER);
    let send = |path: &str| {
        let mut r = agent()
            .post(&format!("{}{path}", p.url()))
            .header("x-api-key", &placeholder)
            .header("content-type", "application/json")
            .send(json!({"model": "m", "max_tokens": 5, "messages": [{"role": "user", "content": "hi"}]}).to_string())
            .unwrap();
        (r.status().as_u16(), r.body_mut().read_to_string().unwrap())
    };
    let (status, _) = send("/anthropic/v1/messages");
    assert_eq!(status, 200);
    let got = f.got.lock().unwrap().clone();
    assert!(got[0].1.iter().any(|(k, v)| k == "x-api-key" && v == KEY));
    // To any other address the key isn't sent.
    let (status, body) = send("/forward/http/127.0.0.1:9/v1/messages");
    assert_eq!(status, 403);
    assert!(body.contains("doesn't send ANTHROPIC_API_KEY"), "{body}");
    let calls = p.end_run().calls;
    let stored = serde_json::to_string(&calls).unwrap();
    assert!(!stored.contains(KEY));
    assert_eq!(calls.len(), 2);
}

/// A key source that counts how often it is asked.
struct Counting(std::sync::atomic::AtomicUsize);

impl logos_llm::KeySource for Counting {
    fn key(&self, _name: &str, _upstream: &str) -> Option<String> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Some(KEY.to_owned())
    }
}

#[test]
fn a_replay_never_asks_for_a_key() {
    let f = fake();
    let rec = proxy(Mode::Record, &f.url);
    rec.begin_run(1, None);
    anthropic(&rec, "one");
    let recorded = rec.end_run().calls;
    let keys = std::sync::Arc::new(Counting(Default::default()));
    let rep = Proxy::start(Options {
        mode: Mode::Replay,
        upstreams: Upstreams::default(),
        secrets: Secrets::default(),
        hooks: None,
        keys: Some(keys.clone()),
    })
    .unwrap();
    // A placeholder that recording would fill in: in replay nothing goes out, so no key is
    // looked up, the one that matches the recording and the one that doesn't alike.
    let placeholder = format!("{}ANTHROPIC_API_KEY", logos_llm::KEY_PLACEHOLDER);
    let send = |content: &str| {
        let r = agent()
            .post(&format!("{}/anthropic/v1/messages", rep.url()))
            .header("x-api-key", &placeholder)
            .header("content-type", "application/json")
            .send(
                json!({"model": "claude-sonnet-4-6", "max_tokens": 50,
                "messages": [{"role": "user", "content": content}]})
                .to_string(),
            )
            .unwrap();
        r.status().as_u16()
    };
    rep.begin_run(1, Some(recorded));
    assert_eq!(send("one"), 200);
    assert_eq!(send("blocked"), 409);
    rep.end_run();
    assert_eq!(keys.0.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// An RFC 3339 time moved on by some milliseconds.
fn shifted(time: &str, ms: f64) -> String {
    let t = chrono::DateTime::parse_from_rfc3339(time).unwrap()
        + chrono::Duration::milliseconds(ms as i64);
    t.to_rfc3339_opts(chrono::SecondsFormat::Millis, false)
}

/// A provider that answers an OpenAI chat call after `delay` with a reply of `bytes` bytes.
fn slow_big_provider(delay: std::time::Duration, bytes: usize) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            std::thread::spawn(move || {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut w = s;
                let mut len = 0;
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap_or(0) == 0 {
                        return;
                    }
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                std::thread::sleep(delay);
                let out = json!({"choices": [{"message": {"content": "x".repeat(bytes)}}],
                    "usage": {"prompt_tokens": 7, "completion_tokens": 3}})
                .to_string();
                let _ = write!(
                    w,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
                    out.len()
                );
                let _ = w.write_all(out.as_bytes());
            });
        }
    });
    url
}

/// The model's client is gone when the proxy sends its slow answer on. The call took its
/// number but must not be left unrecorded, or the recording would skip that number and its
/// replay would stop there. An answered call is recorded whether or not the
/// client still hears it.
#[test]
fn an_answered_call_is_recorded_though_the_client_has_gone() {
    // A reply of several megabytes, so that sending it to a closed connection fails.
    let upstream = slow_big_provider(std::time::Duration::from_millis(400), 24_000_000);
    let p = proxy(Mode::Record, &upstream);
    p.begin_run(1, None);
    for n in 1..=3 {
        let mut s = TcpStream::connect(p.addr()).unwrap();
        let body =
            json!({"model": "m", "messages": [{"role": "user", "content": format!("call {n}")}]})
                .to_string();
        write!(s, "POST /openai/v1/chat/completions HTTP/1.1\r\nhost: x\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
        if n == 2 {
            // The client hears the answer begin, stops reading, and then goes away with the
            // rest unread, as a client that times out or crashes does: the proxy is by then
            // blocked sending a reply far larger than the connection's buffers, and the
            // reset the close sends fails that write on every system (a close without a
            // blocked write fails it only if the system happens to notice in time).
            s.read_exact(&mut [0u8; 1]).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(500));
            drop(s);
        } else {
            let mut out = Vec::new();
            s.read_to_end(&mut out).unwrap();
            assert!(out.starts_with(b"HTTP/1.1 200"));
        }
    }
    let run = p.end_run();
    assert!(run.lost.is_empty(), "{:?}", run.lost);
    let seqs: Vec<u64> = run.calls.iter().map(|c| c.seq).collect();
    assert_eq!(seqs, vec![1, 2, 3], "a call is missing from the recording");
    let gone = &run.calls[1];
    assert_eq!(gone.status, 200);
    assert!(gone.response.len() > 24_000_000);
    assert_eq!((gone.tokens.input, gone.tokens.output), (Some(7), Some(3)));
    assert!(
        gone.error
            .as_deref()
            .is_some_and(|e| e.contains("closed its connection")),
        "{:?}",
        gone.error
    );
    assert!(run.calls[0].error.is_none() && run.calls[2].error.is_none());
}

/// A handler that ends without recording its call (here, a hook that panics before the call is
/// forwarded) is never a silent gap: the run reports which call was lost.
#[test]
fn a_call_that_cannot_be_recorded_is_reported() {
    struct Panics;
    impl logos_llm::Hooks for Panics {
        fn before_forward(&self, _: Provider) -> Result<(), String> {
            panic!("a hook that fails");
        }
    }
    let f = fake();
    let p = Proxy::start(Options {
        mode: Mode::Record,
        upstreams: Upstreams {
            anthropic: f.url.clone(),
            openai: format!("{}/v1", f.url),
            google: f.url.clone(),
            typesafe: f.url.clone(),
            microsoft: String::new(),
        },
        secrets: Secrets::default(),
        hooks: Some(Arc::new(Panics)),
        keys: None,
    })
    .unwrap();
    p.begin_run(4, None);
    let mut s = TcpStream::connect(p.addr()).unwrap();
    let body = json!({"model": "m", "messages": [{"role": "user", "content": "x"}]}).to_string();
    write!(s, "POST /anthropic/v1/messages HTTP/1.1\r\nhost: x\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
    let _ = s.read_to_end(&mut Vec::new());
    let run = p.end_run();
    assert!(run.calls.is_empty());
    assert_eq!(run.lost.len(), 1, "{:?}", run.lost);
    assert!(
        run.lost[0].contains("call 1 of run 4") && run.lost[0].contains("not in the recording"),
        "{}",
        run.lost[0]
    );
}

/// A provider whose first `stalled` requests get no answer for `stall` and whose later ones are
/// answered at once with `answer <content>`, so a retry of a stalled call succeeds.
fn stalling_provider(stalled: usize, stall: std::time::Duration) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let n = seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::thread::spawn(move || {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut w = s;
                let mut len = 0;
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap_or(0) == 0 {
                        return;
                    }
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                if n < stalled {
                    std::thread::sleep(stall);
                }
                let req: Value = serde_json::from_slice(&body).unwrap();
                let out = json!({"choices": [{"message": {"content":
                    format!("answer {}", req["messages"][0]["content"].as_str().unwrap_or(""))}}],
                    "usage": {"prompt_tokens": 7, "completion_tokens": 3}})
                .to_string();
                let _ = write!(
                    w,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{out}",
                    out.len()
                );
            });
        }
    });
    url
}

/// Sends an OpenAI chat call for `content` and returns the open connection.
fn send_chat(p: &Proxy, content: &str) -> TcpStream {
    let mut s = TcpStream::connect(p.addr()).unwrap();
    let body =
        json!({"model": "m", "messages": [{"role": "user", "content": content}]}).to_string();
    write!(s, "POST /openai/v1/chat/completions HTTP/1.1\r\nhost: x\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
    s
}

/// The text of the answer on `s`, read to the end.
fn chat_answer(mut s: TcpStream) -> String {
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    assert!(out.starts_with("HTTP/1.1 200"), "{out}");
    // The body may be chunked: take the JSON object out of it.
    let body = out.split("\r\n\r\n").nth(1).unwrap();
    let v: Value =
        serde_json::from_str(&body[body.find('{').unwrap()..=body.rfind('}').unwrap()]).unwrap();
    v["choices"][0]["message"]["content"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn pause(ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
}

/// The provider doesn't answer for a long time, the client times out and asks again, and the
/// second ask is answered. Both asks took a number but only the second was recorded, which
/// would leave a hole in the numbering. A call
/// nobody heard an answer to is not a call: the recording has the one the model saw, numbered
/// without a hole, the run doesn't wait on the hung provider, and the replay (which answers at
/// once and never times out) makes that one call and gets its answer.
#[test]
fn a_call_the_client_timed_out_on_leaves_no_hole_and_replays() {
    let upstream = stalling_provider(1, std::time::Duration::from_secs(60));
    let p = proxy(Mode::Record, &upstream);
    p.begin_run(1, None);
    // The first ask: the client waits, then gives up.
    let first = send_chat(&p, "what now?");
    pause(700);
    drop(first);
    pause(500);
    // The retry, the same request.
    let second = send_chat(&p, "what now?");
    assert_eq!(chat_answer(second), "answer what now?");
    let t = Instant::now();
    let run = p.end_run();
    assert!(
        t.elapsed() < std::time::Duration::from_secs(10),
        "the run waited on the hung call"
    );
    assert!(run.lost.is_empty(), "{:?}", run.lost);
    assert_eq!(run.calls.iter().map(|c| c.seq).collect::<Vec<_>>(), [1]);
    assert!(run.calls[0].response.contains("answer what now?"));
    assert_eq!(run.abandoned.len(), 1);
    assert_eq!(run.abandoned[0].arrival_seq, 1);
    assert!(run.abandoned[0].waited_ms >= 600.0);
    assert_eq!(
        run.abandoned[0].request["messages"][0]["content"],
        "what now?"
    );

    // Replay: the model asks once, as it did from where it stands, and is answered.
    let replay = proxy(Mode::Replay, "http://127.0.0.1:1");
    replay.begin_run(1, Some(run.calls));
    let got = chat_answer(send_chat(&replay, "what now?"));
    assert_eq!(got, "answer what now?");
    let again = replay.end_run();
    assert!(again.mismatch.is_none(), "{:?}", again.mismatch);
    assert!(again.lost.is_empty() && again.abandoned.is_empty());
}

use std::time::Instant;

/// A call whose client goes away, with no retry, is left out and reported, and the run still
/// ends at once.
#[test]
fn a_cancelled_call_is_not_recorded_and_does_not_hold_the_run() {
    let upstream = stalling_provider(1, std::time::Duration::from_secs(60));
    let p = proxy(Mode::Record, &upstream);
    p.begin_run(3, None);
    let s = send_chat(&p, "never answered");
    pause(600);
    drop(s);
    pause(600);
    let t = Instant::now();
    let run = p.end_run();
    assert!(t.elapsed() < std::time::Duration::from_secs(10));
    assert!(run.calls.is_empty() && run.lost.is_empty());
    assert_eq!(run.abandoned.len(), 1);
    assert_eq!((run.abandoned[0].run, run.abandoned[0].arrival_seq), (3, 1));
    // The next run is untouched by the call still waiting on the provider.
    p.begin_run(4, None);
    assert_eq!(chat_answer(send_chat(&p, "next")), "answer next");
    let next = p.end_run();
    assert_eq!(next.calls.len(), 1);
    assert_eq!(next.calls[0].seq, 1);
    assert!(next.abandoned.is_empty() && next.lost.is_empty());
}

/// Calls made together, one of them abandoned from the middle: the others keep their order and
/// are numbered without the hole.
#[test]
fn concurrent_calls_are_numbered_without_the_abandoned_one() {
    let upstream = stalling_provider(1, std::time::Duration::from_secs(60));
    let p = proxy(Mode::Record, &upstream);
    p.begin_run(1, None);
    let a = send_chat(&p, "a"); // number 1: the provider stalls on it
    pause(300);
    let b = send_chat(&p, "b"); // number 2
    pause(300);
    let c = send_chat(&p, "c"); // number 3
    assert_eq!(chat_answer(b), "answer b");
    assert_eq!(chat_answer(c), "answer c");
    drop(a);
    pause(600);
    let d = send_chat(&p, "d"); // number 4
    assert_eq!(chat_answer(d), "answer d");
    let run = p.end_run();
    assert!(run.lost.is_empty(), "{:?}", run.lost);
    let seen: Vec<(u64, String)> = run
        .calls
        .iter()
        .map(|c| {
            (
                c.seq,
                c.request["messages"][0]["content"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [(1, "b".into()), (2, "c".into()), (3, "d".into())],
        "{seen:?}"
    );
    assert_eq!(run.abandoned.len(), 1);
    assert_eq!(run.abandoned[0].arrival_seq, 1);
}

/// A run in which every client waits for its answer is recorded: numbered 1 to n in the order the
/// calls came, none abandoned.
#[test]
fn a_run_with_no_abandoned_call_is_numbered_as_before() {
    let upstream = stalling_provider(0, std::time::Duration::ZERO);
    let p = proxy(Mode::Record, &upstream);
    p.begin_run(1, None);
    for n in 1..=4 {
        assert_eq!(
            chat_answer(send_chat(&p, &format!("q{n}"))),
            format!("answer q{n}")
        );
    }
    let run = p.end_run();
    assert_eq!(
        run.calls.iter().map(|c| c.seq).collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
    assert!(run.abandoned.is_empty() && run.lost.is_empty());
}
