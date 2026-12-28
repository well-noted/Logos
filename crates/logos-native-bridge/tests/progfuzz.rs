//! Runner for the whole-program fuzz (the progfuzz tool), not part of the engine's own tests.
//! It runs the cases a generator wrote on ONE engine and
//! writes what it saw; comparing is done by a separate script.
//!
//! Environment:
//!   PF_ENGINE   netlogo | native
//!   PF_IN       cases file (one JSON object per line: id, model, command)
//!   PF_OUT      results file (one JSON object per line)
//!   PF_SHARD / PF_SHARDS   process the lines whose index % PF_SHARDS == PF_SHARD (default 0 / 1)
//!   PF_REPEAT   runs of each case on a fresh workspace (default 1); the answers are all kept
//!   PF_SECONDS  wall-clock limit (default 3600)
//!   PF_FRESH    cases per engine process (default 300)
//! Native tree / closures / at-once code is chosen with LOGOS_NATIVE_CLOSURES, LOGOS_JIT, ... in the
//! environment of the process.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use logos_bridge_client::protocol::WorkspaceId;
use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const TIMEOUT: Duration = Duration::from_secs(10);

const REPORTERS: &[&str] = &[
    "snap",
    // where the generator was left; the bridge observes each on the same state
    "random 2147483647",
    "random-float 1",
    "random-normal 0 1",
];

struct Engine {
    netlogo: bool,
    bridge: Option<Bridge>,
    used: usize,
    fresh_every: usize,
}

impl Engine {
    fn fresh(&mut self) {
        if let Some(b) = self.bridge.take() {
            b.kill();
        }
        let bridge = if self.netlogo {
            let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
            let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
                .map(PathBuf::from)
                .expect("LOGOS_BRIDGE_JAR");
            let mut cfg = BridgeConfig::new(home, "7.0.4", jar);
            cfg.extra_jvm_args = vec!["-Xmx768m".into(), "-Xss16m".into()];
            Bridge::spawn(&cfg).expect("the NetLogo bridge")
        } else {
            logos_native_bridge::start().expect("the native bridge")
        };
        self.bridge = Some(bridge);
        self.used = 0;
    }

    /// One run of one case on a fresh workspace: the error text, or the observed values.
    /// The second field is true when it ran out of time.
    fn run(&mut self, model: &str, command: &str) -> (Json, bool) {
        if self.bridge.is_none() || self.used >= self.fresh_every {
            self.fresh();
        }
        self.used += 1;
        let b = self.bridge.as_ref().unwrap();
        let t = Instant::now();
        let ws: WorkspaceId = match b.open_string(model) {
            Ok(r) if r.compiled => r.workspace,
            Ok(r) => {
                let msgs: Vec<String> = r
                    .errors
                    .iter()
                    .map(|e| format!("{} @{:?}", e.message, e.span))
                    .collect();
                let _ = b.dispose(r.workspace);
                return (json!({ "open_error": msgs.join(" | ") }), false);
            }
            Err(e) => return (json!({ "open_error": e.to_string() }), false),
        };
        let ans = match b.command_with_timeout(ws, command, TIMEOUT) {
            Err(e) => json!({ "error": e.to_string(), "world": self.observe(ws) }),
            Ok(()) => json!({ "ok": true, "world": self.observe(ws) }),
        };
        let timed_out = t.elapsed() >= TIMEOUT;
        let b = self.bridge.as_ref().unwrap();
        if timed_out {
            self.used = usize::MAX / 2; // new process next time
        } else {
            let _ = b.dispose(ws);
        }
        (ans, timed_out)
    }

    fn observe(&self, ws: WorkspaceId) -> Json {
        let b = self.bridge.as_ref().unwrap();
        match b.call(
            "workspace.observe",
            json!({ "workspace": ws, "reporters": REPORTERS }),
            TIMEOUT,
        ) {
            Err(e) => json!({ "observe_error": e.to_string() }),
            Ok(o) => {
                let vals: Vec<Json> = o["values"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .map(|v| match v.get("error") {
                        Some(e) => json!({ "error": e["message"] }),
                        None => v.clone(),
                    })
                    .collect();
                json!(vals)
            }
        }
    }
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

#[test]
#[ignore = "needs NetLogo 7.0.4 for PF_ENGINE=netlogo; driven by PF_* variables"]
fn progfuzz() {
    let engine = env_or("PF_ENGINE", "native");
    let input = env_or("PF_IN", "cases.jsonl");
    let output = env_or("PF_OUT", "results.jsonl");
    let shard: usize = env_or("PF_SHARD", "0").parse().unwrap();
    let shards: usize = env_or("PF_SHARDS", "1").parse().unwrap();
    let repeat: usize = env_or("PF_REPEAT", "1").parse().unwrap();
    let seconds: u64 = env_or("PF_SECONDS", "3600").parse().unwrap();
    let fresh_every: usize = env_or("PF_FRESH", "300").parse().unwrap();
    let mut e = Engine {
        netlogo: engine == "netlogo",
        bridge: None,
        used: 0,
        fresh_every,
    };
    if env_or("PF_SERVE", "0") == "1" {
        // read one case per line on stdin, answer with one line "@@" + JSON on stdout
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let line = line.unwrap();
            if line.trim().is_empty() {
                continue;
            }
            let case: Json = serde_json::from_str(&line).unwrap();
            let mut answers = Vec::new();
            let mut timed = false;
            for _ in 0..repeat {
                let (a, t) = e.run(
                    case["model"].as_str().unwrap(),
                    case["command"].as_str().unwrap(),
                );
                answers.push(a);
                if t {
                    timed = true;
                    break;
                }
            }
            let rec =
                json!({ "id": case["id"], "engine": engine, "timeout": timed, "ans": answers });
            println!("@@{rec}");
            std::io::stdout().flush().ok();
        }
        return;
    }
    let started = Instant::now();
    let reader = std::io::BufReader::new(std::fs::File::open(&input).expect("PF_IN"));
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&output)
        .unwrap();
    let (mut n, mut timeouts) = (0u64, 0u64);
    for (idx, line) in reader.lines().enumerate() {
        if idx % shards != shard {
            continue;
        }
        if started.elapsed().as_secs() >= seconds {
            break;
        }
        let line = line.unwrap();
        if line.trim().is_empty() {
            continue;
        }
        let case: Json = serde_json::from_str(&line).unwrap();
        let model = case["model"].as_str().unwrap();
        let command = case["command"].as_str().unwrap();
        let mut answers = Vec::new();
        let mut timed = false;
        for _ in 0..repeat {
            let (a, t) = e.run(model, command);
            answers.push(a);
            if t {
                timed = true;
                break;
            }
        }
        n += 1;
        if timed {
            timeouts += 1;
        }
        let rec = json!({ "id": case["id"], "engine": engine, "timeout": timed, "ans": answers });
        let _ = writeln!(out, "{rec}");
        if n % 200 == 0 {
            out.flush().ok();
            eprintln!(
                "progfuzz {engine} shard {shard}: {n} cases, {timeouts} timeouts, {}s",
                started.elapsed().as_secs()
            );
        }
    }
    out.flush().ok();
    println!(
        "progfuzz {engine} shard {shard}/{shards}: {n} cases, {timeouts} timeouts, {:.0}s",
        started.elapsed().as_secs_f64()
    );
}
