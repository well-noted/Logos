//! A small generative agent-based model end to end, with no provider and no compute: herders,
//! fishers and elders that ask a language model through the Logos LLM bridge
//! (`logos-llm.nls`), answered by the stand-in provider in Anthropic's, OpenAI-compatible and
//! Ollama's formats. `logos run --record-llm` records an experiment through the proxy; a
//! replay with the stand-in stopped gives the same measurements; a replay refuses a changed
//! model or input file and stops at a request that differs from the recording, or at a call
//! beyond it; a token budget stops starting runs and the cache answers identical requests.
//!
//! On the native engine the tests need Python 3 (`LOGOS_TEST_PYTHON`, else `python` on the
//! path); without one each says so and checks nothing. On NetLogo they also need NetLogo
//! 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`), and are ignored by default.

use std::path::{Path, PathBuf};
use std::process::Command;

use logos_llm::standin::StandIn;
use serde_json::Value;

/// The key the bridge sends; it must reach the stand-in and no file of the results.
const KEY: &str = "sk-standin-0123456789-secret";
/// Test values for the decision APIs' keys: Jev's, OpenAI's and Microsoft's.
const DECISION_KEYS: [&str; 3] = [
    "jev-standin-key-0001",
    "sk-standin-openai-0002",
    "msft-standin-key-0003",
];

const CODE: &str = r#"extensions [ py ]
__includes [ "logos-llm.nls" ]

breed [ herders herder ]
breed [ fishers fisher ]
breed [ elders elder ]
breed [ councils council ]
councils-own [ moved raided? ration ]
herders-own [ choice ]
fishers-own [ catch ]
elders-own [ said ]
patches-own [ grass ]
globals [ grazed ]

to setup
  clear-all
  llm-setup
  ask patches [ set grass 5 ]
  create-herders 2 [ setxy random-xcor random-ycor set choice "nothing" ]
  create-fishers 1 [ setxy random-xcor random-ycor set catch 0 ]
  create-elders 1 [ set said "" ]
  set grazed 0
  reset-ticks
end

to go
  ask herders [
    set choice llm-turn
    if choice = "graze" [ ask patch-here [ set grass grass - 1 ] set grazed grazed + 1 ]
    if choice = "move" [ rt random 360 fd 1 ]
  ]
  ask fishers [ set catch catch + llm-number "How many fish do you take today?" 0 5 ]
  ask elders [ set said llm-ask (word "The village grazed " grazed " times. What do you say?") ]
  llm-deliver
  tick
end

to setup-councils
  clear-all
  llm-setup
  create-councils 2 [
    setxy random-xcor random-ycor
    set moved "none"
    set raided? false
    set ration "none"
  ]
  reset-ticks
end

to go-councils
  ask councils [
    set moved llm-decide "migrate"
    set raided? llm-decide "raid"
    set ration llm-decide "ration"
    if moved = "north" [ fd 1 ]
  ]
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
    <experiment name="commons" repetitions="3" sequentialRunOrder="true" runMetricsEveryStep="true" timeLimit="3">
      <setup>setup</setup>
      <go>go</go>
      <metrics>
        <metric>sum [grass] of patches</metric>
        <metric>grazed</metric>
        <metric>sum [catch] of fishers</metric>
        <metric>sum [length said] of elders</metric>
        <metric>[xcor] of herder 0</metric>
      </metrics>
    </experiment>
    <experiment name="councils" repetitions="3" sequentialRunOrder="true" runMetricsEveryStep="true" timeLimit="3">
      <setup>setup-councils</setup>
      <go>go-councils</go>
      <metrics>
        <metric>count councils with [moved = "north"]</metric>
        <metric>count councils with [moved = "south"]</metric>
        <metric>count councils with [raided?]</metric>
        <metric>count councils with [ration = "high"]</metric>
        <metric>sum [ycor] of councils</metric>
      </metrics>
    </experiment>
  </experiments>
</model>"#
    )
}

/// The bridge's settings: herders on Anthropic's API with memory, fishers on an
/// OpenAI-compatible server (as vLLM serves), elders on Ollama, all at the stand-in.
fn settings(url: &str) -> String {
    format!(
        r#"format = 1

[provider]
kind = "anthropic"
model = "stand-in-sonnet"
address = "{url}"
key = "LOGOS_STANDIN_KEY"
max_tokens = 60

[agents.herders]
system = "You are a herder sharing a pasture."
prompt = "The grass here is [grass]. Last time you chose [choice]."
memory = 1
response = "choice"
options = ["graze", "rest", "move"]
on_failure = "retry"
retries = 1

[agents.fishers]
response = "number"
range = [0, 5]
on_failure = "default"
default = 1

[agents.fishers.provider]
kind = "openai"
model = "stand-in-vllm"
address = "{url}/v1"
key = "LOGOS_STANDIN_KEY"

[agents.elders]
response = "text"

[agents.elders.provider]
kind = "ollama"
model = "stand-in-gemma"
address = "{url}"

[decisions.migrate]
kind = "choice"
instructions = "Should the council migrate?"
situation = "Council [who] at tick [ticks]."
options = [{{ name = "stay" }}, {{ name = "north" }}, {{ name = "south" }}]
provider = "jev"
address = "{url}"
pick = "sample"

[decisions.raid]
kind = "predicate"
instructions = "Will the council raid its neighbors?"
situation = "Council [who] at tick [ticks]."
provider = "openai-decisions"
address = "{url}/v1"

[decisions.ration]
kind = "score"
instructions = "How large a ration should the council set?"
situation = "Council [who] at tick [ticks]."
options = [{{ name = "low" }}, {{ name = "medium" }}, {{ name = "high" }}]
provider = "microsoft-decision"
address = "{url}"
"#
    )
}

const BRIDGE: &str = "../logos-llm/bridge";

fn project(url: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(d.join("commons.nlogox"), model_file()).unwrap();
    std::fs::write(d.join("logos-llm.toml"), settings(url)).unwrap();
    for f in ["logos-llm.nls", "logos_llm.py"] {
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(BRIDGE).join(f),
            d.join(f),
        )
        .unwrap();
    }
    std::fs::write(
        d.join("logos.toml"),
        "[project]\nmodel = \"commons.nlogox\"\n\n\
         [[files]]\npath = \"logos-llm.nls\"\nrole = \"code\"\n\n\
         [[files]]\npath = \"logos_llm.py\"\nrole = \"code\"\n\n\
         [[files]]\npath = \"logos-llm.toml\"\nrole = \"config\"\n",
    )
    .unwrap();
    dir
}

/// Python 3 for the model's `py`, or `None` (the test then checks nothing).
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

#[derive(Clone, Copy, PartialEq)]
enum Engine {
    Native,
    NetLogo,
}

impl Engine {
    fn name(self) -> &'static str {
        match self {
            Engine::Native => "native",
            Engine::NetLogo => "netlogo",
        }
    }
}

struct Env {
    python: PathBuf,
    config: tempfile::TempDir,
}

fn logos(e: &Env, args: &[&str]) -> (bool, String) {
    run_logos(e, args, true)
}

/// `logos` with the provider keys set, or, with `keys` false, with none of them set.
fn run_logos(e: &Env, args: &[&str], keys: bool) -> (bool, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_logos"));
    c.args(args)
        .env("LOGOS_CONFIG_DIR", e.config.path())
        // A store of the test's own: the user's credential store is never read.
        .env("LOGOS_SECRETS_STORE", "file")
        .env("LOGOS_SECRETS_FILE", e.config.path().join("secrets.bin"))
        .env("LOGOS_SECRETS_PASSPHRASE", "stand-in")
        .env("LOGOS_STANDIN_KEY", KEY)
        // The decision APIs' default key names, with test values (no real key is ever used).
        .env("JEV_API_KEY", DECISION_KEYS[0])
        .env("OPENAI_API_KEY", DECISION_KEYS[1])
        .env("MICROSOFT_FOUNDRY_KEY", DECISION_KEYS[2])
        .env("LOGOS_HUBNET_ADDRESS", "127.0.0.1");
    for k in ["ANTHROPIC_API_KEY", "GOOGLE_API_KEY", "GEMINI_API_KEY"] {
        c.env_remove(k);
    }
    if !keys {
        for k in [
            "LOGOS_STANDIN_KEY",
            "JEV_API_KEY",
            "OPENAI_API_KEY",
            "MICROSOFT_FOUNDRY_KEY",
        ] {
            c.env_remove(k);
        }
        // A key that is set but empty is the same as none.
        c.env("OPENAI_API_KEY", "");
    }
    // The model's `py:python3` finds this Python first.
    if let Some(dir) = e.python.parent().filter(|d| !d.as_os_str().is_empty()) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs = vec![dir.to_path_buf()];
        dirs.extend(std::env::split_paths(&path));
        c.env("PATH", std::env::join_paths(dirs).unwrap());
    }
    let out = c.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

fn env() -> Option<Env> {
    Some(Env {
        python: python()?,
        config: tempfile::tempdir().unwrap(),
    })
}

fn netlogo_ready() -> bool {
    std::env::var_os("LOGOS_BRIDGE_JAR").is_some_and(|j| Path::new(&j).is_file())
}

fn results(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir.join("results"))
        .map(|d| d.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn newest(dir: &Path, before: &[PathBuf]) -> PathBuf {
    results(dir)
        .into_iter()
        .find(|p| !before.contains(p))
        .expect("a new results folder")
}

fn run_record(folder: &Path, run: u64) -> Value {
    let text = std::fs::read_to_string(folder.join(format!("runs/{run:06}.json"))).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn calls(folder: &Path, run: u64) -> Vec<Value> {
    std::fs::read_to_string(folder.join(format!("llm/run-{run:06}.jsonl")))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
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

/// Records the experiment and returns the results folder.
fn record(e: &Env, engine: Engine, dir: &Path, workers: &str) -> PathBuf {
    record_experiment(e, engine, dir, workers, "commons")
}

fn record_experiment(e: &Env, engine: Engine, dir: &Path, workers: &str, name: &str) -> PathBuf {
    let before = results(dir);
    let folder = dir.to_str().unwrap();
    let (ok, out) = logos(
        e,
        &[
            "run",
            name,
            folder,
            "--engine",
            engine.name(),
            "--workers",
            workers,
            "--record-llm",
        ],
    );
    assert!(ok, "{out}");
    assert!(out.contains("recording language model calls"), "{out}");
    newest(dir, &before)
}

fn replay(e: &Env, recorded: &Path, workers: &str) -> (bool, String) {
    logos(
        e,
        &[
            "run",
            "--replay",
            recorded.to_str().unwrap(),
            "--workers",
            workers,
        ],
    )
}

fn records_replays_and_refuses(engine: Engine) {
    let Some(e) = env() else { return };
    let stand_in = StandIn::start(7).unwrap();
    let dir = project(&stand_in.url());
    let workers = "2";
    let recorded = record(&e, engine, dir.path(), workers);

    // Every call reached the stand-in once, in each provider's format, and is in the recording
    // with its run, position, provider, model, tokens and agent tag.
    let mut total = 0;
    for run in 1..=3u64 {
        let c = calls(&recorded, run);
        // Per step: two herders, one fisher, one elder.
        assert_eq!(c.len(), 12, "run {run}: {c:?}");
        total += c.len();
        for (i, call) in c.iter().enumerate() {
            assert_eq!(call["run"], run);
            assert_eq!(call["seq"], i as u64 + 1);
            assert_eq!(call["status"], 200, "{call}");
            assert!(call["tokens"]["input"].as_u64().unwrap() > 0, "{call}");
            assert!(call["tokens"]["output"].as_u64().unwrap() > 0, "{call}");
            assert!(call["text"].is_string(), "{call}");
        }
        let providers: Vec<&str> = c.iter().map(|x| x["provider"].as_str().unwrap()).collect();
        for p in ["anthropic", "openai", "ollama"] {
            assert!(providers.contains(&p), "{providers:?}");
        }
        let herder = c.iter().find(|x| x["provider"] == "anthropic").unwrap();
        assert_eq!(herder["model"], "stand-in-sonnet");
        assert!(
            herder["agent"].as_str().unwrap().starts_with("herders "),
            "{herder}"
        );
        assert_eq!(c.last().unwrap()["step"], "2");
        let rec = run_record(&recorded, run);
        assert!(rec["record"]["seed"].is_i64(), "{rec}");
        assert_eq!(rec["record"]["llm"]["mode"], "record");
        assert_eq!(rec["record"]["llm"]["calls"], 12);
    }
    assert_eq!(stand_in.calls(), total);
    // The key reached the stand-in and is in no file of the results.
    assert!(
        stand_in
            .received()
            .iter()
            .filter(|r| r.path.ends_with("/v1/messages"))
            .all(|r| r
                .headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("x-api-key") && v == KEY))
    );
    for f in walk(&recorded) {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        assert!(!text.contains(KEY), "{} holds the key", f.display());
    }

    // Replay with the stand-in stopped: no network, same seeds, same measurements.
    stand_in.stop();
    let answered = stand_in.calls();
    let before = results(dir.path());
    let (ok, out) = replay(&e, &recorded, workers);
    assert!(ok, "{out}");
    assert!(
        out.contains("Every replayed run gave the recorded results"),
        "{out}"
    );
    assert_eq!(stand_in.calls(), answered);
    let replayed = newest(dir.path(), &before);
    for run in 1..=3u64 {
        let a = run_record(&recorded, run);
        let b = run_record(&replayed, run);
        assert_eq!(a["record"]["seed"], b["record"]["seed"]);
        assert_eq!(a["result"]["measurements"], b["result"]["measurements"]);
        assert_eq!(b["record"]["llm"]["mode"], "replay");
        assert!(calls(&replayed, run).iter().all(|c| c["replayed"] == true));
    }

    // A replay sends nothing to a provider, so it needs no key: with none set, or set but
    // empty, it gives the same results and never sends a placeholder anywhere.
    let (ok, out) = run_logos(
        &e,
        &[
            "run",
            "--replay",
            recorded.to_str().unwrap(),
            "--workers",
            workers,
        ],
        false,
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("Every replayed run gave the recorded results"),
        "{out}"
    );
    assert_eq!(stand_in.calls(), answered);
    assert!(
        !out.contains(logos_experiment::llm::REPLAY_PLACEHOLDER),
        "{out}"
    );

    // A recording that has lost part of a run is refused, and nothing claims it replayed.
    let calls_file = recorded.join("llm/run-000002.jsonl");
    let whole = std::fs::read_to_string(&calls_file).unwrap();
    let lines: Vec<&str> = whole.lines().collect();
    let damaged = [
        whole[..whole.len() - 20].to_owned(),
        lines[..lines.len() / 2].join("\n") + "\n",
    ];
    for text in damaged {
        std::fs::write(&calls_file, text).unwrap();
        let (ok, out) = replay(&e, &recorded, workers);
        assert!(!ok, "{out}");
        assert!(out.contains("the recording of run 2 is"), "{out}");
        assert!(!out.contains("Every replayed run"), "{out}");
    }
    std::fs::write(&calls_file, &whole).unwrap();
    // With one run's record gone, the others replay and the count is said.
    let record_file = recorded.join("runs/000003.json");
    let kept = std::fs::read(&record_file).unwrap();
    std::fs::remove_file(&record_file).unwrap();
    let (ok, out) = replay(&e, &recorded, workers);
    assert!(ok, "{out}");
    assert!(
        out.contains("2 run(s) replayed of the experiment's 3"),
        "{out}"
    );
    std::fs::write(&record_file, kept).unwrap();
    assert_eq!(stand_in.calls(), answered);

    // A changed model or input file: the replay refuses to start and says what changed.
    let model = dir.path().join("commons.nlogox");
    let original = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, original.replacen("to go", "; edited\nto go", 1)).unwrap();
    let (ok, out) = replay(&e, &recorded, workers);
    assert!(!ok, "{out}");
    assert!(
        out.contains("made with different inputs") && out.contains("commons.nlogox changed"),
        "{out}"
    );
    std::fs::write(&model, &original).unwrap();
    let toml = dir.path().join("logos-llm.toml");
    let original = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, original.replace("sharing a pasture", "on a ranch")).unwrap();
    let (ok, out) = replay(&e, &recorded, workers);
    assert!(!ok, "{out}");
    assert!(out.contains("logos-llm.toml changed"), "{out}");
    std::fs::write(&toml, &original).unwrap();

    // A request that differs from the recording at its position stops the replay, both
    // shown.
    let file = recorded.join("llm/run-000002.jsonl");
    let original = std::fs::read_to_string(&file).unwrap();
    let edited = original.replacen("The grass here is 5", "The grass here is 50", 1);
    assert_ne!(edited, original);
    std::fs::write(&file, &edited).unwrap();
    let (ok, out) = replay(&e, &recorded, "1");
    assert!(!ok, "{out}");
    assert!(out.contains("doesn't match the recording"), "{out}");
    assert!(
        out.contains("The grass here is 50") && out.contains("The grass here is 5."),
        "{out}"
    );

    // A run that makes a call beyond its recording stops the replay too.
    let short: Vec<&str> = original.lines().take(11).collect();
    std::fs::write(&file, short.join("\n") + "\n").unwrap();
    // Its run record says as many, or the replay wouldn't start.
    let record_file = recorded.join("runs/000002.json");
    let kept = std::fs::read(&record_file).unwrap();
    let mut shortened = run_record(&recorded, 2);
    shortened["record"]["llm"]["calls"] = 11.into();
    std::fs::write(&record_file, serde_json::to_vec(&shortened).unwrap()).unwrap();
    let (ok, out) = replay(&e, &recorded, "1");
    assert!(!ok, "{out}");
    assert!(out.contains("beyond the 11 recorded"), "{out}");
    std::fs::write(&record_file, kept).unwrap();
    std::fs::write(&file, &original).unwrap();
}

fn budget_and_cache(engine: Engine) {
    let Some(e) = env() else { return };
    let stand_in = StandIn::start(11).unwrap();
    let dir = project(&stand_in.url());
    let folder = dir.path().to_str().unwrap();

    // A token budget: after the first run's tokens no further run starts.
    let before = results(dir.path());
    let (ok, out) = logos(
        &e,
        &[
            "run",
            "commons",
            folder,
            "--engine",
            engine.name(),
            "--workers",
            "1",
            "--budget-tokens",
            "100",
        ],
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("Stopped starting runs: the token budget of 100 is used up"),
        "{out}"
    );
    let budgeted = newest(dir.path(), &before);
    let skipped: Value =
        serde_json::from_str(&std::fs::read_to_string(budgeted.join("skipped.json")).unwrap())
            .unwrap();
    assert_eq!(skipped["runs"], serde_json::json!([2, 3]));
    assert!(budgeted.join("runs/000001.json").is_file());
    assert!(!budgeted.join("runs/000002.json").exists());
    assert!(e.config.path().join("llm-prices.toml").is_file());

    // The cache: identical requests in the experiment are answered from earlier answers
    // (every run's first herder prompts are the same), noted in the records.
    let asked = stand_in.calls();
    let before = results(dir.path());
    let (ok, out) = logos(
        &e,
        &[
            "run",
            "commons",
            folder,
            "--engine",
            engine.name(),
            "--workers",
            "1",
            "--llm-cache",
        ],
    );
    assert!(ok, "{out}");
    let cached = newest(dir.path(), &before);
    let all: Vec<Value> = (1..=3).flat_map(|r| calls(&cached, r)).collect();
    assert_eq!(all.len(), 36);
    let hits = all.iter().filter(|c| c["cached"] == true).count();
    assert!(hits > 0, "no call answered from the cache");
    assert_eq!(stand_in.calls() - asked, 36 - hits);
    assert_eq!(run_record(&cached, 2)["record"]["llm"]["caching"], true);
}

/// A copy of the project's own files (not its results) in a new folder.
fn copy_project(from: &Path) -> tempfile::TempDir {
    let to = tempfile::tempdir().unwrap();
    for f in [
        "commons.nlogox",
        "logos-llm.toml",
        "logos-llm.nls",
        "logos_llm.py",
        "logos.toml",
    ] {
        std::fs::copy(from.join(f), to.path().join(f)).unwrap();
    }
    to
}

fn export_and_import(engine: Engine) {
    let Some(e) = env() else { return };
    let stand_in = StandIn::start(23).unwrap();
    let dir = project(&stand_in.url());
    let recorded = record(&e, engine, dir.path(), "1");
    stand_in.stop();
    let zip = dir.path().join("commons.replies.zip");
    let (ok, out) = logos(
        &e,
        &[
            "replies",
            "export",
            recorded.to_str().unwrap(),
            "--out",
            zip.to_str().unwrap(),
        ],
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("Exported the replies of 3 run(s), 36 call(s)"),
        "{out}"
    );
    let bytes = std::fs::read(&zip).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains(KEY));
    let (ok, out) = logos(&e, &["replies", "show", zip.to_str().unwrap()]);
    assert!(ok, "{out}");
    assert!(
        out.contains("anthropic/stand-in-sonnet") && out.contains("ollama/stand-in-gemma"),
        "{out}"
    );

    // Into another folder with the same model and files: imported and replayed, no network.
    let other = copy_project(dir.path());
    let (ok, out) = logos(
        &e,
        &[
            "replies",
            "import",
            zip.to_str().unwrap(),
            other.path().to_str().unwrap(),
            "--replay",
        ],
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("The model and input files match the recording"),
        "{out}"
    );
    assert!(
        out.contains("Every replayed run gave the recorded results"),
        "{out}"
    );
    let replayed = results(other.path())
        .into_iter()
        .find(|p| p.to_string_lossy().contains("replay-"))
        .unwrap();
    for run in 1..=3u64 {
        assert_eq!(
            run_record(&recorded, run)["result"]["measurements"],
            run_record(&replayed, run)["result"]["measurements"]
        );
    }
    assert_eq!(stand_in.calls(), 36);

    // A folder whose model differs: refused, with what differs, and nothing written.
    let changed = copy_project(dir.path());
    let model = changed.path().join("commons.nlogox");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, text.replace("set grass 5", "set grass 6")).unwrap();
    let (ok, out) = logos(
        &e,
        &[
            "replies",
            "import",
            zip.to_str().unwrap(),
            changed.path().to_str().unwrap(),
        ],
    );
    assert!(!ok, "{out}");
    assert!(
        out.contains("aren't the ones recorded") && out.contains("commons.nlogox changed"),
        "{out}"
    );
    assert!(!changed.path().join("results").exists());

    // With the project's files in it, it replays from an empty folder.
    let whole = dir.path().join("whole.replies.zip");
    let (ok, out) = logos(
        &e,
        &[
            "replies",
            "export",
            recorded.to_str().unwrap(),
            "--out",
            whole.to_str().unwrap(),
            "--with-model",
            "--license",
            "CC-BY-4.0",
            "--author",
            "Ada Lovelace, 0000-0002-1825-0097",
            "--save-authors",
        ],
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("License: CC-BY-4.0. Authors: Ada Lovelace."),
        "{out}"
    );
    assert!(out.contains("CC BY-NC-SA"), "{out}");
    let toml = std::fs::read_to_string(dir.path().join("logos.toml")).unwrap();
    assert!(
        toml.contains("[[authors]]") && toml.contains("0000-0002-1825-0097"),
        "{toml}"
    );
    // Naming the authors in logos.toml doesn't change the recorded inputs: it still replays.
    let (ok, out) = replay(&e, &recorded, "1");
    assert!(ok, "{out}");
    assert!(
        out.contains("Every replayed run gave the recorded results"),
        "{out}"
    );
    let empty = tempfile::tempdir().unwrap();
    let (ok, out) = logos(
        &e,
        &[
            "replies",
            "import",
            whole.to_str().unwrap(),
            empty.path().to_str().unwrap(),
            "--unpack",
            "--replay",
        ],
    );
    assert!(ok, "{out}");
    assert!(out.contains("Wrote 5 file(s)"), "{out}");
    assert!(
        out.contains("Every replayed run gave the recorded results"),
        "{out}"
    );

    // A file changed after export is refused.
    let mut bytes = std::fs::read(&zip).unwrap();
    let at = bytes.len() / 2;
    bytes[at] ^= 0x55;
    let bad = dir.path().join("bad.replies.zip");
    std::fs::write(&bad, bytes).unwrap();
    let (ok, out) = logos(&e, &["replies", "show", bad.to_str().unwrap()]);
    assert!(!ok, "{out}");
}

/// The decision APIs end to end: councils decide through Jev's, OpenAI's and
/// Microsoft-Decision-1's formats, recorded, then replayed with the stand-in stopped. The
/// choice among options is sampled with the model's own random numbers, so a replay only
/// repeats it if the draws and the recorded probabilities both repeat.
fn decisions_record_and_replay(engine: Engine) {
    let Some(e) = env() else { return };
    let stand_in = StandIn::start(31).unwrap();
    let dir = project(&stand_in.url());
    let recorded = record_experiment(&e, engine, dir.path(), "2", "councils");
    for run in 1..=3u64 {
        let c = calls(&recorded, run);
        // Two councils, three decisions, three ticks.
        assert_eq!(c.len(), 18, "run {run}: {c:?}");
        for provider in ["typesafe", "openai", "microsoft"] {
            let of: Vec<&Value> = c.iter().filter(|x| x["provider"] == provider).collect();
            assert_eq!(of.len(), 6, "{provider}: {c:?}");
            assert!(
                of.iter()
                    .all(|x| x["status"] == 200 && x["tokens"]["input"].as_u64().unwrap() > 0)
            );
        }
        let paths: Vec<&str> = c.iter().filter_map(|x| x["path"].as_str()).collect();
        assert!(
            paths.contains(&"/v1/systemone") && paths.contains(&"/v1/decisions"),
            "{paths:?}"
        );
        assert!(
            paths.contains(&"/providers/microsoft/v1/systemone"),
            "{paths:?}"
        );
        // The probabilities are in the recorded reply.
        let jev = c.iter().find(|x| x["provider"] == "typesafe").unwrap();
        assert!(
            jev["text"].as_str().unwrap().contains("probabilities"),
            "{jev}"
        );
        assert_eq!(jev["step"], "0");
    }
    // Each decision API got its own key and no key is in the results.
    let got = stand_in.received();
    for (needle, key) in [
        ("/v1/systemone", DECISION_KEYS[0]),
        ("/v1/decisions", DECISION_KEYS[1]),
        ("/providers/microsoft/v1/systemone", DECISION_KEYS[2]),
    ] {
        let of: Vec<_> = got.iter().filter(|r| r.path == needle).collect();
        assert!(!of.is_empty(), "{needle}");
        assert!(
            of.iter().all(|r| r.headers.iter().any(|(k, v)| {
                k.eq_ignore_ascii_case("authorization") && v == &format!("Bearer {key}")
            })),
            "{needle}"
        );
    }
    for f in walk(&recorded) {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        for key in DECISION_KEYS {
            assert!(!text.contains(key), "{} holds {key}", f.display());
        }
    }

    stand_in.stop();
    let answered = stand_in.calls();
    let before = results(dir.path());
    let (ok, out) = replay(&e, &recorded, "2");
    assert!(ok, "{out}");
    assert!(
        out.contains("Every replayed run gave the recorded results"),
        "{out}"
    );
    assert_eq!(stand_in.calls(), answered);
    let replayed = newest(dir.path(), &before);
    for run in 1..=3u64 {
        assert_eq!(
            run_record(&recorded, run)["result"]["measurements"],
            run_record(&replayed, run)["result"]["measurements"]
        );
    }
    // The sampled choices vary between runs (different seeds), so the replay is not trivial.
    let ys: std::collections::BTreeSet<String> = (1..=3u64)
        .map(|r| run_record(&recorded, r)["result"]["measurements"].to_string())
        .collect();
    assert!(
        ys.len() > 1,
        "the three runs gave the same measurements: {ys:?}"
    );
}

#[test]
fn native_decisions_record_and_replay() {
    decisions_record_and_replay(Engine::Native);
}

#[test]
#[ignore = "needs NetLogo 7.0.4, the bridge jar (LOGOS_BRIDGE_JAR) and Python 3"]
fn netlogo_decisions_record_and_replay() {
    assert!(netlogo_ready(), "set LOGOS_BRIDGE_JAR to the bridge jar");
    decisions_record_and_replay(Engine::NetLogo);
}

/// Tokens are counted on a run that doesn't record ("always count"): no `llm` folder,
/// no request or reply stored, the run not seeded, and the counts by run, agent and tick in
/// `llm-usage.json` and in the run records. A server that reports no usage leaves them null.
fn counts_without_recording(engine: Engine, usage: bool) {
    let Some(e) = env() else { return };
    let stand_in = if usage {
        StandIn::start(41)
    } else {
        StandIn::start_without_usage(41)
    }
    .unwrap();
    let dir = project(&stand_in.url());
    let before = results(dir.path());
    let (ok, out) = logos(
        &e,
        &[
            "run",
            "commons",
            dir.path().to_str().unwrap(),
            "--engine",
            engine.name(),
            "--workers",
            "2",
        ],
    );
    assert!(ok, "{out}");
    assert!(out.contains("counting language model tokens"), "{out}");
    assert_eq!(stand_in.calls(), 36);
    let folder = newest(dir.path(), &before);
    // Nothing is stored: no calls, no recorded requests or replies anywhere.
    assert!(!folder.join("llm").exists());
    for f in walk(&folder) {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        assert!(!text.contains(KEY), "{} holds the key", f.display());
        assert!(
            !text.contains("Should we graze"),
            "{} holds a prompt",
            f.display()
        );
    }
    // A run isn't seeded or changed by counting.
    let rec = run_record(&folder, 1);
    assert!(rec["record"]["seed"].is_null(), "{rec}");
    assert_eq!(rec["record"]["llm"]["mode"], "count");
    assert_eq!(rec["record"]["llm"]["calls"], 12);
    let file: Value =
        serde_json::from_str(&std::fs::read_to_string(folder.join("llm-usage.json")).unwrap())
            .unwrap();
    assert_eq!(file["mode"], "count");
    assert_eq!(file["total"]["calls"], 36);
    for run in ["1", "2", "3"] {
        let r = &file["runs"][run];
        assert_eq!(r["total"]["calls"], 12, "{r}");
        assert_eq!(r["total"]["failed"], 0);
        let models = r["byModel"].as_object().unwrap();
        for m in [
            "anthropic/stand-in-sonnet",
            "openai/stand-in-vllm",
            "ollama/stand-in-gemma",
        ] {
            assert!(models.contains_key(m), "{models:?}");
        }
        // Calls are tagged: the herders' ticks 0, 1 and 2, two herders asking each tick.
        let herders: u64 = r["byAgentStep"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(a, _)| a.starts_with("herders "))
            .flat_map(|(_, steps)| steps.as_object().unwrap().values())
            .map(|t| t[0].as_u64().unwrap())
            .sum();
        assert_eq!(herders, 6, "{r}");
    }
    if usage {
        assert!(file["total"]["inputTokens"].as_u64().unwrap() > 0, "{file}");
        assert!(file["total"]["outputTokens"].as_u64().unwrap() > 0);
        assert_eq!(file["total"]["callsWithoutUsage"], 0);
        assert_eq!(
            file["total"]["inputTokens"].as_u64().unwrap(),
            (1..=3u64)
                .map(|r| run_record(&folder, r)["record"]["llm"]["inputTokens"]
                    .as_u64()
                    .unwrap())
                .sum::<u64>()
        );
        assert!(
            out.contains("input,") && out.contains("reasoning tokens"),
            "{out}"
        );
    } else {
        // Never an estimate: no usage reported, no count.
        assert_eq!(file["total"]["inputTokens"], Value::Null, "{file}");
        assert_eq!(file["total"]["outputTokens"], Value::Null);
        assert_eq!(file["total"]["callsWithoutUsage"], 36);
        assert!(out.contains("tokens not reported by the provider"), "{out}");
    }
    // It can't be replayed: nothing was recorded.
    let (ok, out) = replay(&e, &folder, "1");
    assert!(!ok, "{out}");
    assert!(out.contains("no recorded language model calls"), "{out}");
    // And a model that never calls a language model counts nothing and says nothing.
}

#[test]
fn native_counts_without_recording() {
    counts_without_recording(Engine::Native, true);
}

#[test]
fn native_counts_nothing_a_server_does_not_report() {
    counts_without_recording(Engine::Native, false);
}

#[test]
#[ignore = "needs NetLogo 7.0.4, the bridge jar (LOGOS_BRIDGE_JAR) and Python 3"]
fn netlogo_counts_without_recording() {
    assert!(netlogo_ready(), "set LOGOS_BRIDGE_JAR to the bridge jar");
    counts_without_recording(Engine::NetLogo, true);
}

#[test]
fn native_exports_and_imports_replies() {
    export_and_import(Engine::Native);
}

#[test]
#[ignore = "needs NetLogo 7.0.4, the bridge jar (LOGOS_BRIDGE_JAR) and Python 3"]
fn netlogo_exports_and_imports_replies() {
    assert!(netlogo_ready(), "set LOGOS_BRIDGE_JAR to the bridge jar");
    export_and_import(Engine::NetLogo);
}

#[test]
fn native_records_replays_and_refuses() {
    records_replays_and_refuses(Engine::Native);
}

#[test]
fn native_budget_and_cache() {
    budget_and_cache(Engine::Native);
}

#[test]
#[ignore = "needs NetLogo 7.0.4, the bridge jar (LOGOS_BRIDGE_JAR) and Python 3"]
fn netlogo_records_replays_and_refuses() {
    assert!(netlogo_ready(), "set LOGOS_BRIDGE_JAR to the bridge jar");
    records_replays_and_refuses(Engine::NetLogo);
}

#[test]
#[ignore = "needs NetLogo 7.0.4, the bridge jar (LOGOS_BRIDGE_JAR) and Python 3"]
fn netlogo_budget_and_cache() {
    assert!(netlogo_ready(), "set LOGOS_BRIDGE_JAR to the bridge jar");
    budget_and_cache(Engine::NetLogo);
}
