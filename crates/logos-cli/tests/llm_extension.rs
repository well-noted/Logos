//! NetLogo's LLM extension recorded on NetLogo: `logos run --record-llm` points the
//! extension's calls at the recording proxy through overlays of the model's configuration
//! files, with the model file unchanged and no key written anywhere; a replay with the
//! stand-in provider stopped gives the same measurements; the exported replies hold no key.
//!
//! Needs NetLogo 7.0.4 with the LLM extension 1.1.0 installed and the bridge jar
//! (`LOGOS_BRIDGE_JAR`), so it is ignored by default; `llm-and-publishing` builds only.

#![cfg(feature = "llm-and-publishing")]

use std::path::{Path, PathBuf};
use std::process::Command;

use logos_llm::standin::StandIn;

/// The key in the model's own configuration file: it must reach the stand-in and nothing
/// Logos writes.
const KEY: &str = "sk-standin-extension-0123456789-secret";

const CODE: &str = r#"extensions [ llm ]
turtles-own [ mood ]
globals [ said ]

to setup
  clear-all
  llm:load-config "config.txt"
  create-turtles 3
  set said 0
  reset-ticks
end

to go
  ask turtles [ set mood llm:chat (word "Turtle " who " at tick " ticks ": how are you?") ]
  let replies llm:chat-all turtles [ -> (word "Batch " who " at " ticks) ]
  set said said + sum map [ r -> length item 1 r ] replies
  tick
end"#;

fn model_file() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-4" height="100" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="100" tickCounterLabel="ticks" maxPycor="4" updateMode="1" maxPxcor="4" minPxcor="-4"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="agents" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="true" timeLimit="2">
      <setup>setup</setup>
      <go>go</go>
      <metrics>
        <metric>said</metric>
        <metric>sum [length mood] of turtles</metric>
      </metrics>
    </experiment>
  </experiments>
</model>"#
    )
}

fn project(url: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(d.join("agents.nlogox"), model_file()).unwrap();
    std::fs::write(
        d.join("config.txt"),
        format!(
            "provider=openai\nmodel=gpt-4o-mini\nopenai_api_key={KEY}\nopenai_base_url={url}/v1\n"
        ),
    )
    .unwrap();
    std::fs::write(
        d.join("logos.toml"),
        "[project]\nmodel = \"agents.nlogox\"\n\n[[files]]\npath = \"config.txt\"\nrole = \"config\"\n",
    )
    .unwrap();
    dir
}

fn logos(config: &Path, args: &[&str]) -> (bool, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_logos"));
    c.args(args)
        .env("LOGOS_CONFIG_DIR", config)
        // A store of the test's own: the user's credential store is never read.
        .env("LOGOS_SECRETS_STORE", "file")
        .env("LOGOS_SECRETS_FILE", config.join("secrets.bin"))
        .env("LOGOS_SECRETS_PASSPHRASE", "stand-in")
        .env("LOGOS_HUBNET_ADDRESS", "127.0.0.1");
    for k in [
        "ANTHROPIC_API_KEY",
        "OPENAI_API_KEY",
        "GOOGLE_API_KEY",
        "GEMINI_API_KEY",
    ] {
        c.env_remove(k);
    }
    let out = c.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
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

fn results(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir.join("results"))
        .map(|d| d.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// No file under `dir` holds the key.
fn keyless(dir: &Path) {
    for f in walk(dir) {
        let bytes = std::fs::read(&f).unwrap();
        assert!(
            !String::from_utf8_lossy(&bytes).contains(KEY),
            "{} holds the key",
            f.display()
        );
    }
}

fn measurements(folder: &Path, run: u64) -> serde_json::Value {
    let text = std::fs::read_to_string(folder.join(format!("runs/{run:06}.json"))).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["result"]["measurements"].clone()
}

#[test]
#[ignore = "needs NetLogo 7.0.4 with the LLM extension 1.1.0 and the bridge jar (LOGOS_BRIDGE_JAR)"]
fn netlogo_records_the_llm_extension_through_its_base_urls() {
    let config = tempfile::tempdir().unwrap();
    let stand_in = StandIn::start(29).unwrap();
    let dir = project(&stand_in.url());
    let model_before = std::fs::read_to_string(dir.path().join("agents.nlogox")).unwrap();
    let folder = dir.path().to_str().unwrap();
    let (ok, out) = logos(
        config.path(),
        &[
            "run",
            "agents",
            folder,
            "--engine",
            "netlogo",
            "--workers",
            "2",
            "--record-llm",
        ],
    );
    assert!(ok, "{out}");
    let recorded = results(dir.path()).pop().expect("a results folder");
    // 2 runs of 2 ticks, 3 turtles asking and a batch of 3: 24 calls, all through the proxy.
    let calls: usize = walk(&recorded.join("llm"))
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .map(|p| std::fs::read_to_string(p).unwrap().lines().count())
        .sum();
    assert_eq!(calls, 24, "{out}");
    assert_eq!(stand_in.calls(), 24);
    assert!(recorded.join("llm/netlogo/worker-0").is_dir());
    keyless(&recorded);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("agents.nlogox")).unwrap(),
        model_before
    );

    // The provider gone: the replay gives the recorded measurements.
    stand_in.stop();
    let (ok, out) = logos(
        config.path(),
        &[
            "run",
            "--replay",
            recorded.to_str().unwrap(),
            "--workers",
            "2",
        ],
    );
    assert!(ok, "{out}");
    let replayed = results(dir.path())
        .into_iter()
        .find(|p| p.to_string_lossy().contains("replay-"))
        .expect("a replay folder");
    for run in 1..=2 {
        assert_eq!(
            measurements(&recorded, run),
            measurements(&replayed, run),
            "{out}"
        );
    }
    keyless(&replayed);

    // The exported replies hold no key, packed or unpacked.
    let zip = dir.path().join("agents.replies.zip");
    let (ok, out) = logos(
        config.path(),
        &[
            "replies",
            "export",
            recorded.to_str().unwrap(),
            "--out",
            zip.to_str().unwrap(),
        ],
    );
    assert!(ok, "{out}");
    assert!(!String::from_utf8_lossy(&std::fs::read(&zip).unwrap()).contains(KEY));
    let other = tempfile::tempdir().unwrap();
    for f in ["agents.nlogox", "config.txt", "logos.toml"] {
        std::fs::copy(dir.path().join(f), other.path().join(f)).unwrap();
    }
    let (ok, out) = logos(
        config.path(),
        &[
            "replies",
            "import",
            zip.to_str().unwrap(),
            other.path().to_str().unwrap(),
        ],
    );
    assert!(ok, "{out}");
    let imported: Vec<PathBuf> = walk(other.path())
        .into_iter()
        .filter(|p| !p.ends_with("config.txt"))
        .collect();
    for f in imported {
        let bytes = std::fs::read(&f).unwrap();
        assert!(
            !String::from_utf8_lossy(&bytes).contains(KEY),
            "{}",
            f.display()
        );
    }
}
