//! `logos run --record-llm` and `--replay` end to end, with the mock bridge standing in for
//! NetLogo and a fake Anthropic endpoint. The mock's
//! model makes two language model calls per run through `ANTHROPIC_BASE_URL`, as a model's
//! Python would, and its metric depends on the seed and the answers. It checks Logos's
//! plumbing, not NetLogo's behavior; ignored by default because it needs Python.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

const KEY: &str = "sk-ant-recording-test-key";

/// A model with a small experiment of three runs whose code asks the mock for LLM calls.
fn model() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/own/aa4-combined/AA4-Combined.nlogox");
    let text = std::fs::read_to_string(src).unwrap();
    let text = text.replacen("<code><![CDATA[", "<code><![CDATA[; mock-llm\n", 1).replacen(
        "<experiments>",
        r#"<experiments>
    <experiment name="llm-check" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false">
      <setup>setup</setup>
      <go>go</go>
      <timeLimit steps="5"/>
      <metrics><metric>count turtles</metric></metrics>
      <enumeratedValueSet variable="x"><value value="1"/><value value="2"/><value value="3"/></enumeratedValueSet>
    </experiment>"#,
        1,
    );
    std::fs::write(dir.path().join("model.nlogox"), text).unwrap();
    dir
}

/// A fake Anthropic API answering with the length of the prompt, counting requests.
fn fake_anthropic() -> (String, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let got = Arc::new(Mutex::new(Vec::new()));
    let g = got.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let g = g.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut w = s;
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    let mut len = 0;
                    let mut head = String::new();
                    loop {
                        let mut h = String::new();
                        r.read_line(&mut h).unwrap();
                        if h.trim().is_empty() {
                            break;
                        }
                        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                            len = v.trim().parse().unwrap();
                        }
                        head.push_str(&h);
                    }
                    let mut body = vec![0; len];
                    r.read_exact(&mut body).unwrap();
                    let body = String::from_utf8(body).unwrap();
                    g.lock().unwrap().push(format!("{line}{head}\n{body}"));
                    let req: Value = serde_json::from_str(&body).unwrap();
                    let prompt = req["messages"][0]["content"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned();
                    let out = json!({"type": "message", "model": "mock-model", "content": [
                        {"type": "text", "text": "x".repeat(prompt.len() % 7 + 1)}],
                        "usage": {"input_tokens": prompt.len(), "output_tokens": 3}})
                    .to_string();
                    write!(w, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{out}", out.len()).unwrap();
                }
            });
        }
    });
    (url, got)
}

struct Mock {
    _scratch: tempfile::TempDir,
    env: Vec<(&'static str, PathBuf)>,
}

fn mock() -> Mock {
    let scratch = tempfile::tempdir().unwrap();
    let java = scratch.path().join("java");
    std::fs::write(
        &java,
        format!(
            "#!/bin/sh\nexec python3 {} \"$@\"\n",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../app/dev/mock-bridge.py")
                .display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let home = scratch.path().join("netlogo");
    std::fs::create_dir_all(home.join("app")).unwrap();
    std::fs::write(home.join("app/netlogo-7.0.4.jar"), "").unwrap();
    let jar = scratch.path().join("bridge.jar");
    std::fs::write(&jar, "").unwrap();
    Mock {
        env: vec![
            ("LOGOS_JAVA", java),
            ("LOGOS_NETLOGO_HOME", home),
            ("LOGOS_BRIDGE_JAR", jar),
        ],
        _scratch: scratch,
    }
}

fn logos(m: &Mock, args: &[&str], upstream: &str, config: &Path) -> (bool, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_logos"));
    c.args(args)
        .env("LOGOS_CONFIG_DIR", config)
        .env("ANTHROPIC_BASE_URL", upstream)
        .env("ANTHROPIC_API_KEY", KEY);
    for (k, v) in &m.env {
        c.env(k, v);
    }
    let out = c.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

fn results(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir.join("results"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    v.sort();
    v
}

fn run_record(folder: &Path, run: u64) -> Value {
    let text = std::fs::read_to_string(folder.join(format!("runs/{run:06}.json"))).unwrap();
    serde_json::from_str::<Value>(&text).unwrap()
}

#[test]
#[ignore = "needs python3; uses app/dev/mock-bridge.py"]
fn records_and_replays_an_experiment() {
    let m = mock();
    let dir = model();
    let config = tempfile::tempdir().unwrap();
    let (upstream, got) = fake_anthropic();
    let folder = dir.path().to_str().unwrap();

    // Record, on two workers (two NetLogo processes).
    let (ok, out) = logos(
        &m,
        &["run", "llm-check", folder, "--workers", "2", "--record-llm"],
        &upstream,
        config.path(),
    );
    assert!(ok, "{out}");
    assert!(out.contains("recording language model calls"), "{out}");
    let recorded = results(dir.path())[0].clone();
    assert_eq!(got.lock().unwrap().len(), 6, "two calls per run");
    for run in 1..=3u64 {
        let calls =
            std::fs::read_to_string(recorded.join(format!("llm/run-{run:06}.jsonl"))).unwrap();
        let calls: Vec<Value> = calls
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(calls.len(), 2);
        assert!(
            calls
                .iter()
                .all(|c| c["run"] == run && c["provider"] == "anthropic")
        );
        assert_eq!(calls[1]["step"], "2");
        let rec = run_record(&recorded, run);
        assert!(rec["record"]["seed"].is_i64(), "{rec}");
        assert_eq!(rec["record"]["llm"]["mode"], "record");
        assert_eq!(rec["record"]["llm"]["calls"], 2);
    }
    // The key reached the provider and appears nowhere in the results.
    assert!(got.lock().unwrap().iter().all(|r| r.contains(KEY)));
    for e in walk(&recorded) {
        let text = std::fs::read_to_string(&e).unwrap_or_default();
        assert!(!text.contains(KEY), "{} holds the key", e.display());
    }

    // Replay with the provider gone: same seeds, every call from the recording, same results.
    let before = got.lock().unwrap().len();
    let (ok, out) = logos(
        &m,
        &[
            "run",
            "--replay",
            recorded.to_str().unwrap(),
            "--workers",
            "2",
        ],
        "http://127.0.0.1:9",
        config.path(),
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("Every replayed run gave the recorded results"),
        "{out}"
    );
    assert_eq!(got.lock().unwrap().len(), before);
    let replayed = results(dir.path())
        .into_iter()
        .find(|p| p.to_string_lossy().contains("replay"))
        .unwrap();
    for run in 1..=3u64 {
        let a = run_record(&recorded, run);
        let b = run_record(&replayed, run);
        assert_eq!(a["record"]["seed"], b["record"]["seed"]);
        assert_eq!(a["result"]["measurements"], b["result"]["measurements"]);
        assert_eq!(b["record"]["llm"]["mode"], "replay");
    }

    // A changed recording: the replay stops at the call that differs and shows both.
    let file = recorded.join("llm/run-000002.jsonl");
    let text = std::fs::read_to_string(&file)
        .unwrap()
        .replacen("run 2 step 1", "run 2 step 9", 1);
    std::fs::write(&file, text).unwrap();
    let (ok, out) = logos(
        &m,
        &[
            "run",
            "--replay",
            recorded.to_str().unwrap(),
            "--workers",
            "1",
        ],
        "http://127.0.0.1:9",
        config.path(),
    );
    assert!(!ok, "{out}");
    assert!(out.contains("doesn't match the recording"), "{out}");
    assert!(
        out.contains("run 2 step 9") && out.contains("run 2 step 1"),
        "{out}"
    );
}

/// A token budget stops starting runs once it is used up and lists the runs it kept out.
#[test]
#[ignore = "needs python3; uses app/dev/mock-bridge.py"]
fn a_token_budget_stops_starting_runs() {
    let m = mock();
    let dir = model();
    let config = tempfile::tempdir().unwrap();
    let (upstream, _got) = fake_anthropic();
    let folder = dir.path().to_str().unwrap();
    // Each run uses about 50 tokens: after two runs, the budget of 60 is used up.
    let (ok, out) = logos(
        &m,
        &[
            "run",
            "llm-check",
            folder,
            "--workers",
            "1",
            "--budget-tokens",
            "60",
        ],
        &upstream,
        config.path(),
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("Stopped starting runs: the token budget of 60 is used up"),
        "{out}"
    );
    let results = results(dir.path())[0].clone();
    let skipped: Value =
        serde_json::from_str(&std::fs::read_to_string(results.join("skipped.json")).unwrap())
            .unwrap();
    assert_eq!(skipped["runs"], json!([3]));
    assert!(skipped["reason"].as_str().unwrap().contains("token budget"));
    assert!(results.join("runs/000002.json").is_file());
    assert!(!results.join("runs/000003.json").exists());
    // The price table was created for the user to fill in.
    assert!(config.path().join("llm-prices.toml").is_file());
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}
