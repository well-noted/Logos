//! The embedding demo (`examples/llm-embeddings`) end to end with no provider and no compute: the
//! model embeds through the Logos LLM bridge (`llm-embed`, `llm-nearest`), answered by the
//! stand-in provider in Ollama's format. `logos run --record-llm` records the calls; a replay with
//! the stand-in stopped gives the same measurements; the token budget and the cache treat embedding calls like
//! chat calls (docs/llm-embeddings.md).
//!
//! The native engine needs Python 3 (`LOGOS_TEST_PYTHON`, else `python` on the path); without one
//! the test says so and checks nothing. It also skips where the demo's folder is not in the tree.

use std::path::{Path, PathBuf};
use std::process::Command;

use logos_llm::standin::StandIn;
use serde_json::Value;

const DEMO: &str = "../../examples/llm-embeddings";

fn python() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LOGOS_TEST_PYTHON") {
        return Some(PathBuf::from(p));
    }
    let ok = Command::new("python")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("no Python 3 for the model's py extension: nothing checked");
    }
    ok.then(|| PathBuf::from("python"))
}

fn logos(python: &Path, config: &Path, args: &[&str]) -> (bool, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_logos"));
    c.args(args)
        .env("LOGOS_CONFIG_DIR", config)
        .env("LOGOS_SECRETS_STORE", "file")
        .env("LOGOS_SECRETS_FILE", config.join("secrets.bin"))
        .env("LOGOS_SECRETS_PASSPHRASE", "stand-in")
        .env("LOGOS_HUBNET_ADDRESS", "127.0.0.1");
    if let Some(dir) = python.parent().filter(|d| !d.as_os_str().is_empty()) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs = vec![dir.to_path_buf()];
        dirs.extend(std::env::split_paths(&path));
        c.env("PATH", std::env::join_paths(dirs).unwrap());
    }
    let out = c.output().unwrap();
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

/// The demo's files, with its provider's address pointed at the stand-in.
fn project(url: &str) -> Option<tempfile::TempDir> {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join(DEMO);
    if !demo.join("embedding-neighbors.nlogox").is_file() {
        eprintln!("the demo is not in this tree: nothing checked");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    for f in [
        "embedding-neighbors.nlogox",
        "logos-llm.nls",
        "logos_llm.py",
    ] {
        std::fs::copy(demo.join(f), dir.path().join(f)).unwrap();
    }
    let toml = std::fs::read_to_string(demo.join("logos-llm.toml")).unwrap();
    std::fs::write(
        dir.path().join("logos-llm.toml"),
        format!("{toml}address = \"{url}\"\n"),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"embedding-neighbors.nlogox\"\n\n\
         [[files]]\npath = \"logos-llm.nls\"\nrole = \"code\"\n\n\
         [[files]]\npath = \"logos_llm.py\"\nrole = \"code\"\n\n\
         [[files]]\npath = \"logos-llm.toml\"\nrole = \"config\"\n",
    )
    .unwrap();
    Some(dir)
}

fn newest(dir: &Path, before: &[PathBuf]) -> PathBuf {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir.join("results"))
        .map(|d| d.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default();
    v.sort();
    v.into_iter()
        .find(|p| !before.contains(p))
        .expect("a new results folder")
}

fn existing(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir.join("results"))
        .map(|d| d.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default()
}

fn run_record(folder: &Path, run: u64) -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(folder.join(format!("runs/{run:06}.json"))).unwrap(),
    )
    .unwrap()
}

fn calls(folder: &Path, run: u64) -> Vec<Value> {
    std::fs::read_to_string(folder.join(format!("llm/run-{run:06}.jsonl")))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn the_embedding_demo_records_replays_and_counts_toward_the_budget() {
    let Some(python) = python() else { return };
    let stand_in = StandIn::start(3).unwrap();
    let Some(dir) = project(&stand_in.url()) else {
        return;
    };
    let config = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();
    let before = existing(dir.path());
    let (ok, out) = logos(
        &python,
        config.path(),
        &[
            "run",
            "neighbors",
            folder,
            "--engine",
            "native",
            "--workers",
            "1",
            "--record-llm",
        ],
    );
    assert!(ok, "{out}");
    let recorded = newest(dir.path(), &before);
    let mut total = 0;
    for run in 1..=2u64 {
        let c = calls(&recorded, run);
        // Six worries in setup, and the question at each of two steps.
        assert_eq!(c.len(), 8, "run {run}: {c:?}");
        total += c.len();
        for call in &c {
            assert_eq!(call["status"], 200, "{call}");
            assert!(
                call["path"].as_str().unwrap().ends_with("/api/embed"),
                "{call}"
            );
            assert!(call["text"].is_null(), "{call}");
            assert!(call["tokens"]["input"].as_u64().unwrap() > 0, "{call}");
        }
        assert_eq!(c[7]["request"]["model"], "nomic-embed-text");
        assert_eq!(c[7]["step"], "1");
        assert_eq!(run_record(&recorded, run)["record"]["llm"]["calls"], 8);
    }
    assert_eq!(stand_in.calls(), total);

    // With the stand-in stopped, a replay gives the recorded measurements.
    stand_in.stop();
    let before = existing(dir.path());
    let (ok, out) = logos(
        &python,
        config.path(),
        &[
            "run",
            "--replay",
            recorded.to_str().unwrap(),
            "--workers",
            "1",
        ],
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("Every replayed run gave the recorded results"),
        "{out}"
    );
    let replayed = newest(dir.path(), &before);
    for run in 1..=2u64 {
        let a = run_record(&recorded, run);
        let b = run_record(&replayed, run);
        assert_eq!(a["result"]["measurements"], b["result"]["measurements"]);
        assert!(calls(&replayed, run).iter().all(|c| c["replayed"] == true));
    }

    // The input tokens of embedding calls count toward the experiment's token budget: after
    // the first run's, no further run starts.
    let stand_in = StandIn::start(3).unwrap();
    let budgeted = project(&stand_in.url()).unwrap();
    let folder = budgeted.path().to_str().unwrap();
    let before = existing(budgeted.path());
    let (ok, out) = logos(
        &python,
        config.path(),
        &[
            "run",
            "neighbors",
            folder,
            "--engine",
            "native",
            "--workers",
            "1",
            "--budget-tokens",
            "10",
        ],
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("Stopped starting runs: the token budget of 10 is used up"),
        "{out}"
    );
    let folder_done = newest(budgeted.path(), &before);
    assert!(folder_done.join("runs/000001.json").is_file());
    assert!(!folder_done.join("runs/000002.json").exists());

    // The cache answers a repeated embedding request without calling the provider.
    let asked = stand_in.calls();
    let before = existing(budgeted.path());
    let (ok, out) = logos(
        &python,
        config.path(),
        &[
            "run",
            "neighbors",
            folder,
            "--engine",
            "native",
            "--workers",
            "1",
            "--llm-cache",
        ],
    );
    assert!(ok, "{out}");
    let cached = newest(budgeted.path(), &before);
    let all: Vec<Value> = (1..=2).flat_map(|r| calls(&cached, r)).collect();
    assert_eq!(all.len(), 16);
    let hits = all.iter().filter(|c| c["cached"] == true).count();
    assert!(hits > 0, "no embedding was answered from the cache");
    assert_eq!(stand_in.calls() - asked, 16 - hits);
}
