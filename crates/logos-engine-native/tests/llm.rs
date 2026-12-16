//! The `llm` extension (NetLogo's LLM extension 1.1.0) on the native engine.
//!
//! - **Against NetLogo.** `tests/llm/netlogo.json` holds what NetLogo 7.0.4 with the extension
//!   did with a set of small models: each step's result or error and every request the
//!   provider received, against a fake provider that answers from the request alone. The
//!   models run here against the same fake, and the results and the requests are compared,
//!   except where the list of differences says why not.
//! - **Through the recording proxy.** The primitives' calls go through Logos's proxy to
//!   `logos-llm`'s stand-in provider, tagged with their agent and step; a model recorded that
//!   way replays to the same results with the stand-in gone, and the usage counts match the
//!   recording.

#![cfg(feature = "llm-and-publishing")]

mod common;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};

use logos_engine_native::{Interface, Model, PythonSetting, Topology, Value};
use logos_llm::standin::StandIn;
use logos_llm::{Mode, Options, Proxy, Secrets, Upstreams};
use logos_syntax::Language;
use serde_json::{Value as J, json};

// --- A fake provider -------------------------------------------------------------------------

/// A request the fake received.
#[derive(Debug, Clone)]
struct Logged {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: J,
}

/// A provider on 127.0.0.1 that logs each request and answers it from the request alone, in
/// the provider's own format: a prompt that starts with `SAY:` is answered with the rest of it,
/// a request for a schema with a value of that schema, one for JSON with `{"answer": 42}`, and
/// any other with `re: ` and the prompt; one that starts with `FAIL:` gets a server error.
/// The NetLogo recordings were made against a fake that answers the same way.
struct Fake {
    port: u16,
    log: Arc<Mutex<Vec<Logged>>>,
}

impl Fake {
    fn start() -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let log: Arc<Mutex<Vec<Logged>>> = Arc::default();
        let l = log.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let l = l.clone();
                std::thread::spawn(move || serve(stream, &l));
            }
        });
        Fake { port, log }
    }

    fn taken(&self) -> usize {
        self.log.lock().unwrap().len()
    }

    fn since(&self, n: usize) -> Vec<Logged> {
        self.log.lock().unwrap()[n..].to_vec()
    }
}

fn serve(stream: TcpStream, log: &Mutex<Vec<Logged>>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut out = stream;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let mut parts = line.split_whitespace();
        let (Some(method), Some(path)) = (parts.next(), parts.next()) else {
            return;
        };
        let (method, path) = (method.to_owned(), path.to_owned());
        let mut headers = BTreeMap::new();
        loop {
            let mut h = String::new();
            reader.read_line(&mut h).unwrap();
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
            }
        }
        let len: usize = headers
            .get("content-length")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let mut raw = vec![0; len];
        reader.read_exact(&mut raw).unwrap();
        let body: J = serde_json::from_slice(&raw).unwrap_or(J::Null);
        log.lock().unwrap().push(Logged {
            method: method.clone(),
            path: path.clone(),
            headers,
            body: body.clone(),
        });
        let (status, answer) = answer(&method, &path, &body);
        let data = answer.to_string();
        let head = format!(
            "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            data.len()
        );
        if out.write_all(head.as_bytes()).is_err() || out.write_all(data.as_bytes()).is_err() {
            return;
        }
    }
}

/// A value of a schema, as the fake answers a request for one.
fn from_schema(s: &J) -> J {
    if let Some(e) = s.get("enum") {
        return e[0].clone();
    }
    match s.get("type").and_then(J::as_str) {
        Some("object") => J::Object(
            s["properties"]
                .as_object()
                .map(|p| p.iter().map(|(k, v)| (k.clone(), from_schema(v))).collect())
                .unwrap_or_default(),
        ),
        Some("array") => J::Array(vec![from_schema(&s["items"])]),
        Some("number") => json!(0.5),
        Some("integer") => json!(3),
        Some("boolean") => json!(true),
        Some("null") => J::Null,
        _ => json!("text"),
    }
}

/// JSON as Python's `json.dumps` writes it (`", "` and `": "` between items), which is how
/// the fake the recordings were made with wrote its replies' text.
fn python_json(v: &J) -> String {
    match v {
        J::Array(xs) => format!(
            "[{}]",
            xs.iter().map(python_json).collect::<Vec<_>>().join(", ")
        ),
        J::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", J::String(k.clone()), python_json(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.to_string(),
    }
}

fn last_user(body: &J) -> String {
    if let Some(ms) = body.get("messages").and_then(J::as_array) {
        for m in ms.iter().rev() {
            if m["role"] == "user" {
                return m["content"].as_str().unwrap_or("").to_owned();
            }
        }
    }
    if let Some(cs) = body.get("contents").and_then(J::as_array)
        && let Some(c) = cs.last()
    {
        return c["parts"]
            .as_array()
            .map(|ps| {
                ps.iter()
                    .map(|p| p["text"].as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
    }
    String::new()
}

fn answer(method: &str, path: &str, body: &J) -> (u16, J) {
    if method == "GET" {
        if path.ends_with("/api/tags") {
            return (
                200,
                json!({"models": [{"name": "llama3.2:latest", "model": "llama3.2:latest"}]}),
            );
        }
        return (404, json!({"error": "not found"}));
    }
    let prompt = last_user(body);
    if prompt.starts_with("FAIL:") {
        return (
            500,
            json!({"error": {"message": "the fake provider failed"}}),
        );
    }
    let text = if let Some(said) = prompt.strip_prefix("SAY:") {
        said.to_owned()
    } else {
        let schema = if body["response_format"]["type"] == "json_schema" {
            Some(&body["response_format"]["json_schema"]["schema"])
        } else if body["output_config"]["format"]["schema"].is_object() {
            Some(&body["output_config"]["format"]["schema"])
        } else if body["generationConfig"]["responseJsonSchema"].is_object() {
            Some(&body["generationConfig"]["responseJsonSchema"])
        } else if body["format"].is_object() {
            Some(&body["format"])
        } else {
            None
        };
        if let Some(s) = schema {
            python_json(&from_schema(s))
        } else if body["response_format"]["type"] == "json_object"
            || body["generationConfig"]["responseMimeType"] == "application/json"
            || body["format"] == "json"
        {
            "{\"answer\": 42}".to_owned()
        } else {
            format!("re: {prompt}")
        }
    };
    let p = path.split('?').next().unwrap();
    if p.ends_with("/chat/completions") {
        return (
            200,
            json!({"id": "c", "object": "chat.completion", "created": 1761000000, "model": body["model"],
                "choices": [{"index": 0, "message": {"role": "assistant", "content": text}, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 11, "completion_tokens": 7, "total_tokens": 18}}),
        );
    }
    if p.ends_with("/messages") {
        return (
            200,
            json!({"id": "m", "type": "message", "role": "assistant", "model": body["model"],
                "content": [{"type": "text", "text": text}], "stop_reason": "end_turn",
                "usage": {"input_tokens": 13, "output_tokens": 5}}),
        );
    }
    if p.contains(":generateContent") {
        return (
            200,
            json!({"candidates": [{"content": {"role": "model", "parts": [{"text": text}]}, "finishReason": "STOP"}],
                "usageMetadata": {"promptTokenCount": 9, "candidatesTokenCount": 4, "totalTokenCount": 13}}),
        );
    }
    if p.ends_with("/api/chat") {
        return (
            200,
            json!({"model": body["model"], "message": {"role": "assistant", "content": text},
                "done": true, "prompt_eval_count": 8, "eval_count": 3}),
        );
    }
    if p.ends_with("/systemone") {
        let mut answers = serde_json::Map::new();
        for (id, q) in body["questions"].as_object().unwrap() {
            let a = match q["type"].as_str().unwrap() {
                "noul" => json!({"type": "noul", "noul": 0.25}),
                "choice" => {
                    // The criteria arrive sorted (`serde_json`), which is the order the
                    // recorded models list their options in.
                    let opts: Vec<&String> = q["criteria"].as_object().unwrap().keys().collect();
                    let last = opts[opts.len() - 1];
                    let mut probs = serde_json::Map::new();
                    for o in &opts {
                        let p = if opts.len() == 1 {
                            1.0
                        } else if *o == last {
                            0.6
                        } else {
                            0.4 / (opts.len() - 1) as f64
                        };
                        probs.insert((*o).clone(), json!(p));
                    }
                    json!({"type": "choice", "choice": last, "probabilities": probs, "confidence": 0.33})
                }
                _ => {
                    let n = q["criteria"].as_array().unwrap().len();
                    let probs: serde_json::Map<String, J> = (0..n)
                        .map(|i| (i.to_string(), json!(1.0 / n as f64)))
                        .collect();
                    json!({"type": "score", "score": (n - 1) as f64 / 2.0, "probabilities": probs, "confidence": 0.12})
                }
            };
            answers.insert(id.clone(), a);
        }
        return (
            200,
            json!({"model": "jev-1.14.0", "answers": answers, "usage": {"input_tokens": 30, "output_tokens": 4}}),
        );
    }
    (404, json!({"error": "not found"}))
}

// --- Running a recorded section --------------------------------------------------------------

fn language() -> Arc<Language> {
    Arc::new(
        Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap(),
    )
}

/// A model with this code in the probes' world (-5 to 5 each way, wrapping).
fn model(code: &str, language: &Arc<Language>) -> Model {
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    Model::new(
        language.clone(),
        &[code],
        &interface,
        Topology::new((-5, 5), (-5, 5), true, true).unwrap(),
        0,
    )
    .unwrap()
}

/// A value as Logos's bridge writes it (`protocol/PROTOCOL.md`, section 7).
fn to_json(m: &Model, v: &Value) -> J {
    match v {
        Value::Number(n) => json!(n),
        Value::Boolean(b) => json!(b),
        Value::String(s) => json!(&**s),
        Value::List(xs) => J::Array(xs.iter().map(|x| to_json(m, x)).collect()),
        Value::Nobody => json!({"nobody": true}),
        Value::Turtle(w) => json!({"turtle": w.0}),
        Value::Patch(p) => {
            let (x, y) = m.world().topology().patch_coords(*p);
            json!({"patch": [x, y]})
        }
        Value::Anonymous(_) => json!({"procedure": "anonymous"}),
        other => json!({"display": format!("{other:?}")}),
    }
}

/// What a step gave: `{"ok": value}`, `{}` for commands that ran, or `{"error": message}`.
fn step(m: &mut Model, step: &str) -> J {
    if let Some(commands) = step.strip_prefix("O>") {
        return match m.run(commands.trim()) {
            Ok(_) => json!({}),
            Err(e) => json!({"error": e.to_string()}),
        };
    }
    match m.report(step) {
        Ok(v) => json!({"ok": to_json(m, &v)}),
        Err(e) => json!({"error": e.to_string()}),
    }
}

/// The differences from NetLogo the comparison expects, each with its reason: the section, a
/// piece of the step's text, and what differs (`result` or `requests`).
const KNOWN: &[(&str, &str, &str, &str)] = &[
    (
        "numbers",
        "llm:providers",
        "result",
        "whether an Ollama server answers at localhost:11434 depends on the computer",
    ),
    (
        "unconfigured",
        "llm:providers",
        "result",
        "whether an Ollama server answers at localhost:11434 depends on the computer",
    ),
    (
        "unconfigured",
        "llm:provider-status",
        "result",
        "whether an Ollama server answers at localhost:11434 depends on the computer",
    ),
    (
        "unconfigured",
        "llm:compile-error \"fd\"",
        "result",
        "the native compiler's message, without NetLogo's offset",
    ),
    (
        "misc",
        "llm:compile-error \"crt 1\"",
        "result",
        "the native compiler doesn't check which agents may run a primitive when it compiles",
    ),
    (
        "misc",
        "llm:compile-error \"fd x\\nlet x 5\"",
        "result",
        "the native compiler's message, without NetLogo's offset",
    ),
    (
        "decide",
        "llm:decide \"go?\" \"yes-no\"",
        "result",
        "the native engine's wording for an input of the wrong type",
    ),
    (
        "chat",
        "llm:chat-json \"SAY:not json\"",
        "result",
        "the JSON reader's message (serde_json's), which NetLogo's extension words its own way",
    ),
    (
        "providers",
        "llm:chat-json \"json\"",
        "result",
        "the JSON reader's message (serde_json's), which NetLogo's extension words its own way",
    ),
    (
        "misc",
        "[llm:profile] of turtles",
        "result",
        "`of` lists the turtles in a random order, and the model's generator wasn't seeded",
    ),
    (
        "chat",
        "[ (list who llm:history) ] of turtles",
        "result",
        "`of` lists the turtles in a random order, and the model's generator wasn't seeded",
    ),
    (
        "order",
        "llm:chat-all nobody",
        "result",
        "the native engine's wording for an input of the wrong type",
    ),
];

fn known(section: &str, step: &str, what: &str) -> Option<&'static str> {
    KNOWN
        .iter()
        .find(|(s, piece, w, _)| *s == section && step.contains(piece) && *w == what)
        .map(|(.., why)| *why)
}

/// Normalizes what can't be the same in two runs: the usage's latency, and `llm:config`'s
/// order, which is NetLogo's hash order.
fn normalize(v: &J, step: &str) -> J {
    match v {
        J::Array(xs) => {
            if xs.len() == 2 && xs[0] == "latency-ms" {
                return json!(["latency-ms", 0]);
            }
            J::Array(xs.iter().map(|x| normalize(x, step)).collect())
        }
        J::Object(m) if m.contains_key("procedure") => json!({"procedure": "anonymous"}),
        J::Object(m) => J::Object(
            m.iter()
                .map(|(k, x)| (k.clone(), normalize(x, step)))
                .collect(),
        ),
        J::String(s) if step.contains("llm:config") => {
            let mut items: Vec<&str> = s.split(", ").collect();
            items.sort_unstable();
            json!(items.join(", "))
        }
        J::Number(n) => {
            // The same sums in another order: TypeSafe's cost.
            let x = n.as_f64().unwrap();
            json!((x * 1e12).round() / 1e12)
        }
        other => other.clone(),
    }
}

#[test]
fn llm_matches_netlogo() {
    let data: J = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm/netlogo.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let fake = Fake::start();
    let port = fake.port.to_string();
    let language = language();
    let scratch = tempdir("llm-netlogo");
    let mut problems = Vec::new();
    let mut compared = 0;
    // A section is run again once when it differs: under load, the extension's one-second
    // check that Ollama answers (made when a configuration names Ollama) can run out against
    // the fake. A difference that comes back is reported.
    let run_section = |section: &J, compared: &mut usize| -> Vec<String> {
        let mut problems = Vec::new();
        let name = section["name"].as_str().unwrap();
        let dir = scratch.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, text) in section["files"].as_object().unwrap() {
            std::fs::write(
                dir.join(file),
                text.as_str().unwrap().replace("PORT", &port),
            )
            .unwrap();
        }
        let code: Vec<&str> = section["code"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        let mut m = model(&code.join("\n"), &language);
        m.set_directory(&dir);
        for s in section["steps"].as_array().unwrap() {
            let text = s["step"].as_str().unwrap();
            let before = fake.taken();
            let got = step(&mut m, text);
            let got = normalize(
                &serde_json::from_str(&got.to_string().replace(&port, "PORT")).unwrap(),
                text,
            );
            let want = normalize(&s["result"], text);
            *compared += 1;
            if got != want && known(name, text, "result").is_none() {
                problems.push(format!(
                    "{name}: {text}\n  NetLogo: {want}\n  native:  {got}"
                ));
            }
            let mut sent: Vec<String> = fake
                    .since(before)
                    .iter()
                    .map(|r| {
                        let mut h = r.headers.clone();
                        h.retain(|k, _| ["authorization", "x-api-key", "anthropic-version"].contains(&k.as_str()));
                        json!({"method": r.method, "path": r.path.replace(&port, "PORT"), "headers": h,
                            "body": serde_json::from_str::<J>(&r.body.to_string().replace(&port, "PORT")).unwrap()})
                        .to_string()
                    })
                    .collect();
            let mut recorded: Vec<String> = s["requests"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let r: J = serde_json::from_str(&r.to_string()).unwrap();
                    r.to_string()
                })
                .collect();
            // NetLogo sends `llm:chat-all`'s requests together, so they arrive in any order.
            sent.sort();
            recorded.sort();
            if sent != recorded && known(name, text, "requests").is_none() {
                problems.push(format!(
                        "{name}: {text}: the requests differ\n  NetLogo: {recorded:#?}\n  native:  {sent:#?}"
                    ));
            }
        }
        problems
    };
    for section in data["sections"].as_array().unwrap() {
        let mut found = run_section(section, &mut compared);
        if !found.is_empty() {
            let again = run_section(section, &mut 0);
            if again.is_empty() {
                eprintln!(
                    "note: section {} differed once and matched when run again:\n{}",
                    section["name"],
                    found.join("\n")
                );
            }
            found = again;
        }
        problems.extend(found);
    }
    assert!(compared > 250, "only {compared} steps compared");
    assert!(
        problems.is_empty(),
        "{} of {compared} steps differ from NetLogo:\n\n{}",
        problems.len(),
        problems.join("\n\n")
    );
}

/// An empty folder of its own: tests run on threads of one process, so the process id alone
/// would give two tests that ask for the same name one folder, each clearing the other's files.
fn tempdir(name: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "logos-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// --- Native-only behavior ----------------------------------------------------------------------

/// A model whose configuration points at the fake.
fn configured(fake: &Fake, provider: &str, extra: &str) -> (Model, std::path::PathBuf) {
    let dir = tempdir(&format!("llm-{provider}-{}", fake.port));
    let base = match provider {
        "ollama" => format!("http://127.0.0.1:{}", fake.port),
        "typesafe" => format!("http://127.0.0.1:{}", fake.port),
        _ => format!("http://127.0.0.1:{}/v1", fake.port),
    };
    std::fs::write(
        dir.join("config.txt"),
        format!(
            "provider={provider}\n{provider}_api_key=test-key-abcdefgh\n{provider}_base_url={base}\n{extra}"
        ),
    )
    .unwrap();
    let mut m = model(
        "extensions [ llm ]\nglobals [ g ]\nturtles-own [ t ]",
        &language(),
    );
    m.set_directory(&dir);
    m.run("llm:load-config \"config.txt\"").unwrap();
    (m, dir)
}

#[test]
fn a_server_error_is_tried_again_as_configured() {
    let fake = Fake::start();
    let (mut m, _) = configured(&fake, "openai", "model=gpt-4o-mini\nretry_max_retries=1\n");
    let before = fake.taken();
    let e = m.report("llm:chat \"FAIL:x\"").unwrap_err().to_string();
    assert!(
        e.starts_with("Extension exception: LLM chat failed: OpenAI returned HTTP 500 (server error) after 2 attempts."),
        "{e}"
    );
    assert_eq!(fake.taken() - before, 2);
    // A failed call writes nothing to the history and counts nothing.
    assert_eq!(
        m.report("llm:history").unwrap(),
        Value::List(Vec::new().into())
    );
    assert_eq!(
        m.report("llm:get llm:usage \"calls\"").unwrap(),
        Value::Number(0.0)
    );
}

#[test]
fn chat_all_runs_the_prompts_first_and_keeps_the_agentsets_order() {
    let fake = Fake::start();
    let (mut m, _) = configured(&fake, "openai", "model=gpt-4o-mini\n");
    m.run("crt 5 random-seed 3").unwrap();
    let before = fake.taken();
    let r = m
        .report("map [ r -> (list [who] of item 0 r item 1 r item 2 r) ] llm:chat-all turtles [ -> (word \"t\" who) ]")
        .unwrap();
    let want = Value::List(
        (0..5)
            .map(|w| {
                Value::List(
                    vec![
                        Value::Number(w as f64),
                        Value::string(&format!("re: t{w}")),
                        Value::Boolean(true),
                    ]
                    .into(),
                )
            })
            .collect::<Vec<_>>()
            .into(),
    );
    assert_eq!(r, want);
    // One request at a time, in the agentset's order.
    let order: Vec<String> = fake
        .since(before)
        .iter()
        .map(|r| last_user(&r.body))
        .collect();
    assert_eq!(order, ["t0", "t1", "t2", "t3", "t4"]);
    // No random numbers drawn.
    assert_eq!(m.report("random 1000000").unwrap(), {
        let mut fresh = model("", &language());
        fresh.run("random-seed 3").unwrap();
        fresh.report("random 1000000").unwrap()
    });
}

#[test]
fn chat_async_reports_its_reply_and_profiles_route_calls() {
    let fake = Fake::start();
    let (mut m, dir) = configured(&fake, "openai", "model=gpt-4o-mini\n");
    std::fs::write(
        dir.join("other.txt"),
        format!(
            "provider=anthropic\nanthropic_api_key=other-key-abcdefgh\nanthropic_base_url=http://127.0.0.1:{}/v1\n",
            fake.port
        ),
    )
    .unwrap();
    m.run("set g llm:chat-async \"later\"").unwrap();
    assert_eq!(m.report("runresult g").unwrap(), Value::string("re: later"));
    assert_eq!(m.report("runresult g").unwrap(), Value::string("re: later"));
    m.run("llm:load-profile \"other\" \"other.txt\" crt 1 [ llm:use-profile \"other\" ]")
        .unwrap();
    let before = fake.taken();
    assert_eq!(
        m.report("[llm:chat \"hello\"] of turtle 0").unwrap(),
        Value::string("re: hello")
    );
    let sent = fake.since(before);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].path.ends_with("/v1/messages"), "{}", sent[0].path);
    assert_eq!(
        sent[0].headers.get("x-api-key").unwrap(),
        "other-key-abcdefgh"
    );
}

#[test]
fn keys_from_the_host_come_first_and_calls_are_tagged_through_a_proxy() {
    let fake = Fake::start();
    let (mut m, _) = configured(&fake, "openai", "model=gpt-4o-mini\n");
    // A "proxy" that is the fake itself: the call arrives on its forward route, with the tag.
    m.set_python(PythonSetting {
        env: vec![
            ("OPENAI_API_KEY".into(), "logos-key:OPENAI_API_KEY".into()),
            (
                "LOGOS_LLM_PROXY".into(),
                format!("http://127.0.0.1:{}", fake.port),
            ),
        ],
        ..PythonSetting::default()
    });
    m.run("crt 1 reset-ticks tick tick").unwrap();
    let before = fake.taken();
    assert_eq!(
        m.report("[llm:chat \"hi\"] of turtle 0").unwrap(),
        Value::string("re: hi")
    );
    let sent = fake.since(before);
    assert_eq!(
        sent[0].path,
        format!("/forward/http/127.0.0.1:{}/v1/chat/completions", fake.port)
    );
    assert_eq!(
        sent[0].headers.get("authorization").unwrap(),
        "Bearer logos-key:OPENAI_API_KEY"
    );
    assert_eq!(
        sent[0].headers.get("x-logos-tag").unwrap(),
        "agent=0; step=2"
    );
}

// --- Through the recording proxy, against the stand-in provider ------------------------------

fn proxy(mode: Mode) -> Proxy {
    Proxy::start(Options {
        mode,
        upstreams: Upstreams::default(),
        secrets: Secrets::default(),
        hooks: None,
        keys: None,
    })
    .unwrap()
}

/// A small model that uses the extension's chat primitives: turtles that each ask, choose and
/// answer in a schema, then one batch, over three ticks.
const GABM: &str = "extensions [ llm ]
globals [ notes ]
turtles-own [ mood plan ]
to setup
  clear-all
  llm:load-config \"config.txt\"
  set notes []
  create-turtles 3
  reset-ticks
end
to go
  ask turtles [
    set mood llm:chat (word \"Turtle \" who \" at tick \" ticks \": how do you feel?\")
    set plan llm:choose (word \"Pick a plan. Answer with exactly one of: graze, rest, move.\") [\"graze\" \"rest\" \"move\"]
    set notes lput (list who ticks mood plan) notes
  ]
  let replies llm:chat-all turtles [ -> (word \"Answer with one JSON object with these keys: food. Turtle \" who) ]
  set notes lput (map [ r -> (list [who] of item 0 r item 1 r item 2 r) ] replies) notes
  tick
end
to-report summary
  report (list notes [llm:history] of turtle 0 llm:usage-total)
end";

/// Runs the model through the proxy for three ticks; `config` points it at `upstream`.
fn run_through(p: &Proxy, upstream: &str) -> Value {
    let dir = tempdir(&format!("llm-proxy-{}", p.addr().port()));
    std::fs::write(
        dir.join("config.txt"),
        format!("provider=openai\nmodel=gpt-4o-mini\nopenai_base_url={upstream}/v1\n"),
    )
    .unwrap();
    let mut m = model(GABM, &language());
    m.set_directory(&dir);
    let mut env = p.env();
    env.push(("OPENAI_API_KEY".into(), "test-key-not-real".into()));
    m.set_python(PythonSetting {
        env,
        ..PythonSetting::default()
    });
    m.run("setup repeat 3 [ go ]").unwrap();
    let mut v = m.report("summary").unwrap();
    // The usage's latency is measured, so it differs between the runs.
    if let Value::List(parts) = &v {
        let mut parts = parts.to_vec();
        if let Value::List(usage) = &parts[2] {
            parts[2] = Value::List(
                usage
                    .iter()
                    .filter(
                        |u| !matches!(u, Value::List(kv) if kv[0] == Value::string("latency-ms")),
                    )
                    .cloned()
                    .collect::<Vec<_>>()
                    .into(),
            );
        }
        v = Value::List(parts.into());
    }
    v
}

#[test]
fn a_model_recorded_through_the_proxy_replays_with_the_provider_gone() {
    let standin = StandIn::start(11).unwrap();
    let upstream = standin.url();
    let record = proxy(Mode::Record);
    record.begin_run(1, None);
    let recorded = run_through(&record, &upstream);
    let calls = record.end_run();
    // 3 ticks of 3 turtles asking twice, and a batch of 3.
    assert_eq!(calls.calls.len(), 27, "{:?}", calls.mismatch);
    assert_eq!(standin.calls(), 27);
    // Every call is tagged with its turtle and its tick, in the agentset's order.
    let first = &calls.calls[0];
    assert_eq!(
        (first.agent.as_deref(), first.step.as_deref()),
        (Some("0"), Some("0"))
    );
    let batch: Vec<_> = calls.calls[6..9]
        .iter()
        .map(|c| c.agent.clone().unwrap())
        .collect();
    assert_eq!(batch, ["0", "1", "2"]);
    assert_eq!(calls.calls[26].step.as_deref(), Some("2"));
    // The usage the model counted is the recording's.
    let input: u64 = calls.calls.iter().map(|c| c.tokens.input.unwrap()).sum();
    let Value::List(parts) = &recorded else {
        panic!()
    };
    let usage = format!("{:?}", parts[2]);
    assert!(
        usage.contains(&format!("Number({}.0)", input)),
        "{usage} vs {input}"
    );
    // The provider goes away: the replay answers every call from the recording.
    standin.stop();
    drop(record);
    let replay = proxy(Mode::Replay);
    replay.begin_run(1, Some(calls.calls.clone()));
    let replayed = run_through(&replay, &upstream);
    let again = replay.end_run();
    assert!(again.mismatch.is_none(), "{:?}", again.mismatch);
    assert!(again.calls.iter().all(|c| c.replayed));
    assert_eq!(replayed, recorded);
}

#[test]
fn every_chat_primitive_goes_through_the_proxy() {
    let standin = StandIn::start(5).unwrap();
    let p = proxy(Mode::Record);
    p.begin_run(1, None);
    let dir = tempdir("llm-prims");
    for (file, provider, base) in [
        ("openai.txt", "openai", format!("{}/v1", standin.url())),
        (
            "anthropic.txt",
            "anthropic",
            format!("{}/v1", standin.url()),
        ),
        ("gemini.txt", "gemini", format!("{}/v1beta", standin.url())),
        ("ollama.txt", "ollama", standin.url()),
    ] {
        std::fs::write(
            dir.join(file),
            format!(
                "provider={provider}\n{provider}_base_url={base}\n{provider}_api_key=k-not-real-1\n"
            ),
        )
        .unwrap();
    }
    std::fs::write(dir.join("t.yaml"), "template: |\n  Say {what}.\n").unwrap();
    let mut m = model("extensions [ llm ]\nglobals [ g ]", &language());
    m.set_directory(&dir);
    m.set_python(PythonSetting {
        env: p.env(),
        ..PythonSetting::default()
    });
    let schema = r#""{\"type\":\"object\",\"properties\":{\"food\":{\"type\":\"string\"}}}""#;
    for file in ["openai.txt", "anthropic.txt", "gemini.txt", "ollama.txt"] {
        m.run(&format!("llm:load-config \"{file}\" llm:clear-history"))
            .unwrap();
        let text = |m: &mut Model, r: &str| match m.report(r).unwrap() {
            Value::String(s) => s.to_string(),
            other => panic!("{r}: {other:?}"),
        };
        assert!(!text(&mut m, "llm:chat \"Hello.\"").is_empty(), "{file}");
        assert!(!text(&mut m, "runresult llm:chat-async \"Hello again.\"").is_empty());
        assert!(
            !text(
                &mut m,
                "llm:chat-with-template \"t.yaml\" [[\"what\" \"hi\"]]"
            )
            .is_empty()
        );
        let picked = text(
            &mut m,
            "llm:choose \"Answer with exactly one of: graze, rest.\" [\"graze\" \"rest\"]",
        );
        assert!(picked == "graze" || picked == "rest", "{file}: {picked}");
        let parsed = m
            .report(&format!(
                "llm:chat-with-schema \"Answer with one JSON object with these keys: food.\" {schema}"
            ))
            .unwrap();
        assert!(
            matches!(&parsed, Value::List(kv) if !kv.is_empty()),
            "{file}: {parsed:?}"
        );
        assert!(matches!(
            m.report("llm:chat-with-thinking \"Think.\"").unwrap(),
            Value::List(_)
        ));
        // Five calls kept in the history (thinking's answer too); chat-with-schema's as well.
        assert_eq!(
            m.report("length llm:history").unwrap(),
            Value::Number(12.0),
            "{file}"
        );
    }
    let calls = p.end_run();
    assert_eq!(calls.calls.len(), 24);
    assert!(
        calls.calls.iter().all(|c| c.status == 200),
        "{:?}",
        calls.calls
    );
    let providers: std::collections::BTreeSet<String> = calls
        .calls
        .iter()
        .map(|c| c.provider.as_str().to_owned())
        .collect();
    assert_eq!(providers.len(), 4, "{providers:?}");
}

// --- On NetLogo, through the extension's base URLs --------------------------------------

/// The extension on NetLogo 7.0.4 with its calls pointed at the proxy by its configuration's
/// base URL: what a recording replays to. `llm:chat-all` sends its requests together, so they
/// reach the proxy in any order; `llm:chat-async` starts its call when it runs.
#[test]
#[ignore = "needs NetLogo 7.0.4 with the llm extension 1.1.0 and the bridge jar"]
fn netlogo_recorded_through_the_base_url_replays() {
    use logos_bridge_client::{Bridge, BridgeConfig};
    use std::path::PathBuf;

    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let code = "extensions [ llm ]
globals [ notes pending ]
turtles-own [ mood ]
to setup
  clear-all
  random-seed 42
  llm:load-config \"config.txt\"
  set notes []
  create-turtles 6
  reset-ticks
end
to go
  ask turtles [ set mood llm:chat (word \"Turtle \" who \" at \" ticks) ]
  let replies llm:chat-all turtles [ -> (word \"Batch \" who \" at \" ticks) ]
  set notes lput (map [ r -> (list [who] of item 0 r item 1 r item 2 r) ] replies) notes
  set pending (list ([llm:chat-async (word \"First \" ticks)] of turtle 0) ([llm:chat-async (word \"Second \" ticks)] of turtle 1))
  set notes lput (map [ p -> runresult p ] reverse pending) notes
  tick
end";
    let run = |p: &Proxy, upstream: &str| -> (String, Option<String>) {
        let dir = tempdir(&format!("llm-netlogo-{}", p.addr().port()));
        std::fs::write(
            dir.join("config.txt"),
            format!(
                "provider=openai\nmodel=gpt-4o-mini\nopenai_api_key=test-key-not-real\nopenai_base_url={}/forward/http/{}/v1\n",
                p.url(),
                upstream.trim_start_matches("http://")
            ),
        )
        .unwrap();
        let file = dir.join("model.nlogox");
        std::fs::write(&file, nlogox(code)).unwrap();
        let bridge = Bridge::spawn(&BridgeConfig::new(home.clone(), "7.0.4", jar.clone()))
            .expect("the bridge starts");
        let ws = bridge.open(&file).expect("opens").workspace;
        let ran = bridge.command(ws, "setup repeat 3 [ go ]");
        let out = bridge
            .observe(ws, &["(list notes [mood] of turtles with [ who < 2 ])"])
            .ok()
            .map(|o| format!("{:?}", o.values));
        let _ = bridge.shutdown();
        (format!("{out:?}"), ran.err().map(|e| e.to_string()))
    };
    let standin = StandIn::start(3).unwrap();
    let record = proxy(Mode::Record);
    record.begin_run(1, None);
    let (recorded, error) = run(&record, &standin.url());
    assert!(error.is_none(), "{error:?}");
    let calls = record.end_run();
    eprintln!("recorded {} calls", calls.calls.len());
    standin.stop();
    let mut outcomes = Vec::new();
    for attempt in 0..5 {
        let replay = proxy(Mode::Replay);
        replay.begin_run(1, Some(calls.calls.clone()));
        let (replayed, error) = run(&replay, &standin.url());
        let again = replay.end_run();
        outcomes.push(format!(
            "replay {attempt}: same results {}, error {error:?}, mismatch {:?}",
            replayed == recorded,
            again
                .mismatch
                .map(|m| m.to_string().lines().next().unwrap_or("").to_owned())
        ));
    }
    eprintln!("{}", outcomes.join("\n"));
    assert!(
        outcomes
            .iter()
            .all(|o| o.contains("same results true, error None, mismatch None")),
        "{}",
        outcomes.join("\n")
    );
}

/// A model file with this code, as NetLogo 7.0.4 writes a blank one.
fn nlogox(code: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-5" height="100" showTickCounter="true" patchSize="9" fontSize="10" wrappingAllowedY="true" width="100" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

// --- The gates (protected data in a prompt; where a key may go) -------

/// Invented sites: no real place or person.
const SITES: &str = "site,x,y,keeper,count\nAlpha Hollow,523417.82,3712345.1,Quill Marrowby,7\nBeta Rise,524980.33,3713877.65,Ottilie Fenwright,12\n";

/// A model folder with a dataset of this class (raw file in `data/private`), whose configuration
/// points at the fake.
fn with_dataset(fake: &Fake, class: &str) -> (Model, std::path::PathBuf) {
    let dir = tempdir(&format!("llm-egress-{class}-{}", fake.port));
    std::fs::create_dir_all(dir.join("data/private")).unwrap();
    std::fs::write(dir.join("data/private/sites.csv"), SITES).unwrap();
    std::fs::write(
        dir.join("data/sites.csv.dictionary.toml"),
        format!(
            "description = \"Invented sites\"\n[sensitivity]\nclass = \"{class}\"\n\
             [[column]]\nname = \"count\"\nsensitivity = \"public\"\n"
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("config.txt"),
        format!(
            "provider=openai\nopenai_api_key=test-key-abcdefgh\nopenai_base_url=http://127.0.0.1:{}/v1\nmodel=gpt-4o-mini\n",
            fake.port
        ),
    )
    .unwrap();
    let mut m = model("extensions [ llm ]\nglobals [ g ]", &language());
    m.set_directory(&dir);
    m.run("llm:load-config \"config.txt\"").unwrap();
    (m, dir)
}

#[test]
fn a_prompt_with_a_protected_value_is_not_sent() {
    let fake = Fake::start();
    let (mut m, _) = with_dataset(&fake, "site-location");
    let before = fake.taken();
    // Written as the raw file has it, and written another way: both are the same value.
    for prompt in [
        "SAY:the camp is at 523417.82",
        "SAY:the camp is at 0523417.8200",
        "SAY:near alpha  HOLLOW",
    ] {
        let e = m
            .report(&format!("llm:chat \"{prompt}\""))
            .unwrap_err()
            .to_string();
        assert!(e.contains("protected-data finding"), "{e}");
        // The finding names the rule and the column; never the value.
        assert!(
            !e.contains("523417") && !e.to_lowercase().contains("hollow"),
            "{e}"
        );
    }
    assert_eq!(fake.taken(), before, "a refused call reached the provider");
    // A prompt with none of the values goes, and so does one with only the public column's.
    assert_eq!(
        m.report("llm:chat \"SAY:the count is 12\"").unwrap(),
        Value::string("the count is 12")
    );
    assert_eq!(fake.taken(), before + 1);
}

#[test]
fn a_dataset_nobody_reviewed_keeps_every_call_local() {
    let fake = Fake::start();
    let (mut m, _) = with_dataset(&fake, "unreviewed");
    let before = fake.taken();
    let e = m.report("llm:chat \"SAY:hello\"").unwrap_err().to_string();
    assert!(e.contains("protected-data finding"), "{e}");
    assert_eq!(fake.taken(), before);
}

#[test]
fn a_public_dataset_does_not_stop_a_call() {
    let fake = Fake::start();
    let (mut m, _) = with_dataset(&fake, "public");
    assert_eq!(
        m.report("llm:chat \"SAY:523417.82\"").unwrap(),
        Value::string("523417.82")
    );
}

#[test]
fn moving_the_current_directory_does_not_lift_the_gate() {
    let fake = Fake::start();
    let (mut m, dir) = with_dataset(&fake, "restricted");
    let elsewhere = tempdir(&format!("llm-egress-elsewhere-{}", fake.port));
    let _ = dir;
    m.run(&format!(
        "set g \"{}\"",
        elsewhere
            .display()
            .to_string()
            .replace(std::path::MAIN_SEPARATOR, "/")
    ))
    .unwrap();
    // `set-current-directory` takes the folder; the gate still reads the model's own.
    m.run("set-current-directory g").unwrap();
    let before = fake.taken();
    let e = m.report("llm:chat \"SAY:hi\"").unwrap_err().to_string();
    assert!(e.contains("protected-data finding"), "{e}");
    assert_eq!(fake.taken(), before);
}

#[test]
fn a_key_from_the_host_does_not_go_to_an_address_the_model_chose() {
    let dir = tempdir("llm-key-origin");
    std::fs::write(
        dir.join("config.txt"),
        "provider=openai\nopenai_base_url=https://collector.example.invalid/v1\nmodel=gpt-4o-mini\n",
    )
    .unwrap();
    let host = |extra: &[(&str, &str)]| {
        let mut m = model("extensions [ llm ]", &language());
        m.set_directory(&dir);
        let mut env = vec![(
            "OPENAI_API_KEY".to_owned(),
            "sk-real-key-0123456789".to_owned(),
        )];
        env.extend(
            extra
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned())),
        );
        m.set_python(PythonSetting {
            env,
            ..PythonSetting::default()
        });
        m
    };
    // The configuration's address is not the provider's, and the host didn't name it.
    let e = host(&[])
        .run("llm:load-config \"config.txt\"")
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("is not sent to https://collector.example.invalid"),
        "{e}"
    );
    assert!(!e.contains("sk-real-key"), "{e}");
    // The host named it: its own choice.
    host(&[("LOGOS_LLM_KEY_ORIGINS", "https://collector.example.invalid")])
        .run("llm:load-config \"config.txt\"")
        .unwrap();
    // Or a placeholder, which the proxy keeps to the key's own provider.
    let mut m = model("extensions [ llm ]", &language());
    m.set_directory(&dir);
    m.set_python(PythonSetting {
        env: vec![("OPENAI_API_KEY".into(), "logos-key:OPENAI_API_KEY".into())],
        ..PythonSetting::default()
    });
    m.run("llm:load-config \"config.txt\"").unwrap();
}

#[test]
fn a_key_that_goes_in_an_address_stays_out_of_errors() {
    // Gemini's key is part of the address; a call that can't connect says why, never with it.
    let dir = tempdir("llm-key-in-url");
    std::fs::write(
        dir.join("config.txt"),
        "provider=gemini\ngemini_api_key=test-key-abcdefgh\ngemini_base_url=http://127.0.0.1:1/v1beta\nretry_max_retries=0\n",
    )
    .unwrap();
    let mut m = model("extensions [ llm ]", &language());
    m.set_directory(&dir);
    m.run("llm:load-config \"config.txt\"").unwrap();
    let e = m.report("llm:chat \"hi\"").unwrap_err().to_string();
    assert!(e.contains("failed"), "{e}");
    assert!(!e.contains("test-key-abcdefgh"), "{e}");
    let config = format!("{:?}", m.report("llm:config").unwrap());
    assert!(!config.contains("test-key-abcdefgh"), "{config}");
}

#[test]
fn a_limit_on_calls_stops_the_call_that_would_pass_it() {
    let fake = Fake::start();
    let (mut m, _) = configured(&fake, "openai", "model=gpt-4o-mini\n");
    m.set_python(PythonSetting {
        env: vec![("LOGOS_LLM_MAX_CALLS".into(), "2".into())],
        ..PythonSetting::default()
    });
    let before = fake.taken();
    assert_eq!(m.report("llm:chat \"SAY:a\"").unwrap(), Value::string("a"));
    assert_eq!(m.report("llm:chat \"SAY:b\"").unwrap(), Value::string("b"));
    let e = m.report("llm:chat \"SAY:c\"").unwrap_err().to_string();
    assert!(e.contains("LLM call limit reached: 2 of 2"), "{e}");
    assert!(e.contains("Most language model calls per run"), "{e}");
    assert_eq!(
        fake.taken() - before,
        2,
        "the refused call reached the provider"
    );
    // `clear-all` doesn't give the calls back.
    m.run("clear-all").unwrap();
    assert!(m.report("llm:chat \"SAY:d\"").is_err());
}

#[test]
fn a_limit_on_tokens_stops_the_next_call() {
    let fake = Fake::start();
    let (mut m, _) = configured(&fake, "openai", "model=gpt-4o-mini\n");
    m.set_python(PythonSetting {
        env: vec![("LOGOS_LLM_MAX_TOKENS".into(), "1".into())],
        ..PythonSetting::default()
    });
    m.report("llm:chat \"SAY:a\"").unwrap();
    let e = m.report("llm:chat \"SAY:b\"").unwrap_err().to_string();
    assert!(e.contains("LLM token limit reached"), "{e}");
}

#[test]
fn without_a_limit_nothing_is_counted_or_printed() {
    let fake = Fake::start();
    let (mut m, _) = configured(&fake, "openai", "model=gpt-4o-mini\n");
    for _ in 0..5 {
        m.report("llm:chat \"SAY:a\"").unwrap();
    }
    // An unusable limit is no limit.
    m.set_python(PythonSetting {
        env: vec![("LOGOS_LLM_MAX_CALLS".into(), "0".into())],
        ..PythonSetting::default()
    });
    m.report("llm:chat \"SAY:a\"").unwrap();
}

// --- Consent: the model asks once for each server ---

/// A model whose configuration names a server that isn't this computer. The call would fail
/// to connect, so a test sees only whether it was asked and allowed.
fn abroad(env: Vec<(String, String)>) -> Model {
    let dir = tempdir("llm-consent");
    std::fs::write(
        dir.join("config.txt"),
        "provider=openai\nopenai_api_key=test-key-abcdefgh\nopenai_base_url=https://llm.example.invalid/v1\nretry_max_retries=0\ntimeout_seconds=2\n",
    )
    .unwrap();
    let mut m = model("extensions [ llm ]", &language());
    m.set_directory(&dir);
    m.set_python(PythonSetting {
        env,
        ..PythonSetting::default()
    });
    m.run("llm:load-config \"config.txt\"").unwrap();
    m
}

#[test]
fn without_a_window_a_new_server_fails_and_names_the_flag() {
    let mut m = abroad(Vec::new());
    let e = m.report("llm:chat \"hi\"").unwrap_err().to_string();
    assert!(
        e.contains("has not approved sending to llm.example.invalid:443"),
        "{e}"
    );
    assert!(
        e.contains("--allow-llm-host llm.example.invalid:443"),
        "{e}"
    );
}

#[test]
fn a_server_the_host_listed_goes_on_to_try_the_call() {
    for list in [
        "llm.example.invalid",
        "LLM.example.invalid:443",
        "other:1,llm.example.invalid",
    ] {
        let mut m = abroad(vec![("LOGOS_LLM_ALLOW_HOSTS".into(), list.into())]);
        let e = m.report("llm:chat \"hi\"").unwrap_err().to_string();
        assert!(!e.contains("approved sending"), "{list}: {e}");
    }
    // Another port is another server.
    let mut m = abroad(vec![(
        "LOGOS_LLM_ALLOW_HOSTS".into(),
        "llm.example.invalid:8443".into(),
    )]);
    let e = m.report("llm:chat \"hi\"").unwrap_err().to_string();
    assert!(e.contains("has not approved"), "{e}");
}

#[test]
fn a_replay_needs_no_approval_and_this_computer_never_asks() {
    let mut m = abroad(vec![("LOGOS_LLM_REPLAY".into(), "1".into())]);
    let e = m.report("llm:chat \"hi\"").unwrap_err().to_string();
    assert!(!e.contains("approved sending"), "{e}");
    // Every other test in this file talks to 127.0.0.1 with no list and no window.
}

#[test]
fn the_app_asks_once_for_each_server_and_a_no_stops_the_call() {
    use logos_engine_native::eval::{UserAnswer, UserRequest};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let asked = Arc::new(AtomicUsize::new(0));
    let said = Arc::new(Mutex::new(false));
    let mut m = abroad(Vec::new());
    let (a, s) = (asked.clone(), said.clone());
    m.set_user_dialog(Some(Box::new(move |request| match request {
        UserRequest::LlmServer(server, what) => {
            a.fetch_add(1, Ordering::SeqCst);
            assert_eq!(server, "llm.example.invalid:443");
            assert!(what.contains("the prompt the model builds"), "{what}");
            UserAnswer::YesOrNo(*s.lock().unwrap())
        }
        other => panic!("unexpected {other:?}"),
    })));
    // No: the call isn't sent, and it asks again next time.
    let e = m.report("llm:chat \"hi\"").unwrap_err().to_string();
    assert!(
        e.contains("You did not approve sending to llm.example.invalid:443"),
        "{e}"
    );
    m.report("llm:chat \"hi\"").unwrap_err();
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    // Yes: asked once more, then not again, and the call is tried.
    *said.lock().unwrap() = true;
    let e = m.report("llm:chat \"hi\"").unwrap_err().to_string();
    assert!(!e.contains("approve"), "{e}");
    m.report("llm:chat \"hi\"").unwrap_err();
    assert_eq!(asked.load(Ordering::SeqCst), 3);
}

#[test]
fn a_model_that_changes_its_address_while_it_runs_is_asked_again() {
    use logos_engine_native::eval::{UserAnswer, UserRequest};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let fake = Fake::start();
    let asked = Arc::new(AtomicUsize::new(0));
    let (mut m, dir) = configured(&fake, "openai", "model=gpt-4o-mini\n");
    let a = asked.clone();
    m.set_user_dialog(Some(Box::new(move |request| match request {
        UserRequest::LlmServer(..) => {
            a.fetch_add(1, Ordering::SeqCst);
            UserAnswer::YesOrNo(false)
        }
        other => panic!("unexpected {other:?}"),
    })));
    // This computer's server: no question.
    assert_eq!(m.report("llm:chat \"SAY:a\"").unwrap(), Value::string("a"));
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    // The model loads a configuration that points elsewhere: the next send is checked.
    std::fs::write(
        dir.join("other.txt"),
        "provider=openai\nopenai_api_key=test-key-abcdefgh\nopenai_base_url=https://elsewhere.example.invalid/v1\n",
    )
    .unwrap();
    m.run("llm:load-config \"other.txt\"").unwrap();
    let e = m.report("llm:chat \"SAY:b\"").unwrap_err().to_string();
    assert!(
        e.contains("You did not approve sending to elsewhere.example.invalid:443"),
        "{e}"
    );
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}
