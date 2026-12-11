//! Embeddings in the `llm` extension (`docs/llm-embeddings.md`): the call goes through the
//! recording proxy like a chat call, is recorded and replays with the provider gone, counts
//! toward the user's limits, needs the user's approval of the server, and the similarity
//! helpers give the same bits everywhere.
//!
//! No provider is called: the stand-in answers in each provider's format, and
//! `tests/llm/embed-recording.json` is a recording of it that replays with nothing at all.

#![cfg(feature = "llm-and-publishing")]

mod common;

use std::sync::Arc;

use logos_engine_native::{Interface, Model, PythonSetting, Topology, Value};
use logos_llm::standin::{StandIn, embed_text};
use logos_llm::{CallRecord, Mode, Options, Proxy, Secrets, Upstreams};
use logos_syntax::Language;

fn language() -> Arc<Language> {
    Arc::new(
        Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap(),
    )
}

fn model(code: &str) -> Model {
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    Model::new(
        language(),
        &[code],
        &interface,
        Topology::new((-5, 5), (-5, 5), true, true).unwrap(),
        0,
    )
    .unwrap()
}

fn tempdir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("logos-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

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

/// What the model does: two turtles embed a text each, then the observer embeds three texts and
/// compares them. Nothing but the texts is random, so a replay must repeat every number.
const CODE: &str = "extensions [ llm ]
globals [ vs ]
turtles-own [ topic ]
to setup
  clear-all
  llm:load-config \"config.txt\"
  set vs []
  create-turtles 2
  reset-ticks
end
to go
  foreach sort turtles [ t -> ask t [ set topic llm:embed (word \"grass for turtle \" who) ] ]
  set vs fput (llm:embed-all [\"dry grass\" \"wet grass\" \"stone wall\"]) vs
  tick
end
to-report summary
  let v first vs
  report (list vs
    (llm:cosine item 0 v item 1 v)
    (llm:nearest item 0 v but-first v 2)
    ([topic] of turtle 0)
    llm:usage-total)
end";

fn config(provider: &str, upstream: &str) -> String {
    let base = match provider {
        "ollama" => upstream.to_owned(),
        "gemini" => format!("{upstream}/v1beta"),
        _ => format!("{upstream}/v1"),
    };
    format!("provider={provider}\n{provider}_base_url={base}\nretry_max_retries=0\n")
}

/// Runs the model for two ticks through `p` against `upstream`.
fn run_through(p: &Proxy, provider: &str, upstream: &str) -> Value {
    let dir = tempdir(&format!("embed-{provider}-{}", p.addr().port()));
    std::fs::write(dir.join("config.txt"), config(provider, upstream)).unwrap();
    let mut m = model(CODE);
    m.set_directory(&dir);
    let mut env = p.env();
    env.push(("OPENAI_API_KEY".into(), "test-key-not-real".into()));
    env.push(("GEMINI_API_KEY".into(), "test-key-not-real".into()));
    m.set_python(PythonSetting {
        env,
        ..PythonSetting::default()
    });
    m.run("setup repeat 2 [ go ]").unwrap();
    let v = m.report("summary").unwrap();
    // The usage's latency is measured, so it differs between runs: drop it.
    let Value::List(parts) = &v else { panic!() };
    let mut parts = parts.to_vec();
    if let Value::List(usage) = &parts[4] {
        parts[4] = Value::List(
            usage
                .iter()
                .filter(|u| !matches!(u, Value::List(kv) if kv[0] == Value::string("latency-ms")))
                .cloned()
                .collect::<Vec<_>>()
                .into(),
        );
    }
    Value::List(parts.into())
}

fn numbers(v: &Value) -> Vec<f64> {
    let Value::List(items) = v else {
        panic!("{v:?}")
    };
    items
        .iter()
        .map(|x| match x {
            Value::Number(n) => *n,
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn an_embedding_is_recorded_tagged_and_replays_with_the_provider_gone() {
    for (provider, path) in [
        ("openai", "/embeddings"),
        ("ollama", "/api/embed"),
        ("gemini", ":embedContent"),
    ] {
        let standin = StandIn::start(5).unwrap();
        let upstream = standin.url();
        let record = proxy(Mode::Record);
        record.begin_run(1, None);
        let recorded = run_through(&record, provider, &upstream);
        let calls = record.end_run();
        // Two ticks of two turtles and a batch of three.
        assert_eq!(calls.calls.len(), 10, "{provider}: {:?}", calls.mismatch);
        assert_eq!(standin.calls(), 10);
        for c in &calls.calls {
            assert!(c.path.contains(path), "{provider}: {}", c.path);
            assert_eq!(c.text, None);
            assert!(c.error.is_none(), "{:?}", c.error);
        }
        // Tagged with the turtle and the tick, as chat calls are.
        assert_eq!(calls.calls[0].agent.as_deref(), Some("0"));
        assert_eq!(calls.calls[0].step.as_deref(), Some("0"));
        assert_eq!(calls.calls[9].step.as_deref(), Some("1"));
        // The model's own counts are the recording's (Gemini reports none).
        if provider != "gemini" {
            let input: u64 = calls.calls.iter().map(|c| c.tokens.input.unwrap()).sum();
            assert!(input > 0);
            assert!(
                format!("{recorded:?}").contains(&format!("Number({input}.0)")),
                "{provider}: {recorded:?} vs {input}"
            );
        }
        // The first batch's vectors are the stand-in's, to the last bit.
        let Value::List(parts) = &recorded else {
            panic!()
        };
        let Value::List(vs) = &parts[0] else { panic!() };
        let Value::List(batch) = &vs[0] else { panic!() };
        assert_eq!(numbers(&batch[0]), embed_text("dry grass", 16));
        standin.stop();
        drop(record);
        let replay = proxy(Mode::Replay);
        replay.begin_run(1, Some(calls.calls.clone()));
        let replayed = run_through(&replay, provider, &upstream);
        let again = replay.end_run();
        assert!(again.mismatch.is_none(), "{provider}: {:?}", again.mismatch);
        assert!(again.calls.iter().all(|c| c.replayed));
        assert_eq!(replayed, recorded, "{provider}");
        if provider == "openai" && std::env::var_os("LOGOS_WRITE_EMBED_FIXTURE").is_some() {
            let json = serde_json::to_string_pretty(&calls.calls).unwrap();
            std::fs::write(fixture_path(), json + "\n").unwrap();
        }
    }
}

fn fixture_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm/embed-recording.json")
}

#[test]
fn the_checked_in_recording_replays_with_nothing_running() {
    let calls: Vec<CallRecord> =
        serde_json::from_str(&std::fs::read_to_string(fixture_path()).unwrap()).unwrap();
    assert_eq!(calls.len(), 10);
    let replay = proxy(Mode::Replay);
    replay.begin_run(1, Some(calls));
    // The address is one nothing listens on: every call must come from the recording.
    let v = run_through(&replay, "openai", "http://127.0.0.1:9");
    let again = replay.end_run();
    assert!(again.mismatch.is_none(), "{:?}", again.mismatch);
    assert!(again.calls.iter().all(|c| c.replayed));
    let Value::List(parts) = &v else { panic!() };
    // The cosine of "dry grass" and "wet grass" in the recording, to the last bit.
    let Value::Number(c) = &parts[1] else {
        panic!()
    };
    assert_eq!(c.to_bits(), GOLDEN_COSINE_BITS, "{c:?}");
    // "wet grass" is nearer to "dry grass" than "stone wall" is.
    let Value::List(near) = &parts[2] else {
        panic!()
    };
    let Value::List(first) = &near[0] else {
        panic!()
    };
    assert_eq!(first[0], Value::Number(0.0));
}

/// The cosine of the recording's `dry grass` and `wet grass` vectors, computed by the
/// definition in `docs/llm-embeddings.md` with Python's floats, which share the engine's
/// rounding, so a platform or a change of summation order that moved a bit would fail here.
const GOLDEN_COSINE_BITS: u64 = 0x3fe5_8689_19ca_b428;

#[test]
fn the_similarity_helpers_match_their_definition_to_the_bit() {
    let mut m = model("extensions [ llm ]");
    // 0.1 + 0.2 style sums: the order of the sum shows in the last bit.
    let r = m
        .report("llm:cosine [0.1 0.2 0.3 0.4 0.5] [0.5 0.4 0.3 0.2 0.1]")
        .unwrap();
    let a = [0.1_f64, 0.2, 0.3, 0.4, 0.5];
    let b = [0.5_f64, 0.4, 0.3, 0.2, 0.1];
    let dot = |x: &[f64], y: &[f64]| {
        let mut s = 0.0;
        for i in 0..x.len() {
            let p = x[i] * y[i];
            s += p;
        }
        s
    };
    let want = (dot(&a, &b) / (dot(&a, &a).sqrt() * dot(&b, &b).sqrt())).clamp(-1.0, 1.0);
    assert_eq!(r, Value::Number(want));
    // And the bits Python's floats give the same definition (checked once, by hand).
    assert_eq!(want.to_bits(), 0x3fe4_5d17_45d1_745d);
    // Ties keep the candidates' order, and 0-based places.
    let n = m
        .report("llm:nearest [1 0] [[0 1] [1 0] [2 0] [1 1]] 3")
        .unwrap();
    assert_eq!(
        format!("{n:?}"),
        format!(
            "{:?}",
            m.report("[[1 1] [2 1] [3 0.7071067811865475]]").unwrap()
        )
    );
    let e = m.report("llm:cosine [1 2] [1]").unwrap_err().to_string();
    assert!(e.contains("different lengths"), "{e}");
    let e = m.report("llm:cosine [0 0] [1 2]").unwrap_err().to_string();
    assert!(e.contains("zeros"), "{e}");
    let e = m
        .report("llm:nearest [1 0] [[0 0]] 1")
        .unwrap_err()
        .to_string();
    assert!(e.contains("candidate 0"), "{e}");
    assert_eq!(
        m.report("llm:nearest [1 0] [] 3").unwrap(),
        m.report("[]").unwrap()
    );
}

/// A model that embeds, at the stand-in directly (no proxy).
fn direct(standin: &StandIn, provider: &str, env: Vec<(String, String)>) -> Model {
    let dir = tempdir(&format!("embed-direct-{}", standin.addr().port()));
    std::fs::write(
        dir.join("config.txt"),
        format!(
            "{}{provider}_api_key=test-key-abcdefgh\n",
            config(provider, &standin.url())
        ),
    )
    .unwrap();
    let mut m = model("extensions [ llm ]");
    m.set_directory(&dir);
    m.set_python(PythonSetting {
        env,
        ..PythonSetting::default()
    });
    m.run("llm:load-config \"config.txt\"").unwrap();
    m
}

#[test]
fn the_embedding_model_is_the_providers_until_the_model_names_one() {
    let standin = StandIn::start(1).unwrap();
    let mut m = direct(&standin, "openai", Vec::new());
    m.report("llm:embed \"a\"").unwrap();
    m.run("llm:set-embedding-model \"text-embedding-3-large\"")
        .unwrap();
    m.report("llm:embed \"b\"").unwrap();
    let got = standin.received();
    let model = |i: usize| -> String {
        let v: serde_json::Value = serde_json::from_str(&got[i].body).unwrap();
        v["model"].as_str().unwrap().to_owned()
    };
    assert_eq!(model(0), "text-embedding-3-small");
    assert_eq!(model(1), "text-embedding-3-large");
    assert!(got[0].path.ends_with("/v1/embeddings"), "{}", got[0].path);
}

#[test]
fn a_provider_without_embeddings_says_so_and_sends_nothing() {
    let standin = StandIn::start(1).unwrap();
    let mut m = direct(&standin, "anthropic", Vec::new());
    let e = m.report("llm:embed \"a\"").unwrap_err().to_string();
    assert!(e.contains("Anthropic has no embeddings API"), "{e}");
    assert_eq!(standin.calls(), 0);
}

#[test]
fn the_limits_count_an_embedding_like_any_call() {
    let standin = StandIn::start(1).unwrap();
    let mut m = direct(
        &standin,
        "openai",
        vec![("LOGOS_LLM_MAX_CALLS".into(), "2".into())],
    );
    m.report("llm:embed \"a\"").unwrap();
    m.report("llm:embed \"b\"").unwrap();
    let e = m.report("llm:embed \"c\"").unwrap_err().to_string();
    assert!(e.contains("LLM call limit reached: 2 of 2"), "{e}");
    assert_eq!(standin.calls(), 2, "the refused call reached the provider");
    // A batch stops at the call that would pass the limit.
    let mut m = direct(
        &standin,
        "openai",
        vec![("LOGOS_LLM_MAX_CALLS".into(), "1".into())],
    );
    let e = m
        .report("llm:embed-all [\"a\" \"b\"]")
        .unwrap_err()
        .to_string();
    assert!(e.contains("LLM call limit reached"), "{e}");

    let mut m = direct(
        &standin,
        "openai",
        vec![("LOGOS_LLM_MAX_TOKENS".into(), "1".into())],
    );
    m.report("llm:embed \"a long enough text to count\"")
        .unwrap();
    let e = m.report("llm:embed \"b\"").unwrap_err().to_string();
    assert!(e.contains("LLM token limit reached"), "{e}");
}

#[test]
fn a_server_the_user_has_not_approved_gets_no_embedding() {
    let dir = tempdir("embed-consent");
    std::fs::write(
        dir.join("config.txt"),
        "provider=openai\nopenai_api_key=test-key-abcdefgh\nopenai_base_url=https://llm.example.invalid/v1\nretry_max_retries=0\ntimeout_seconds=2\n",
    )
    .unwrap();
    let mut m = model("extensions [ llm ]");
    m.set_directory(&dir);
    m.run("llm:load-config \"config.txt\"").unwrap();
    let e = m.report("llm:embed \"hi\"").unwrap_err().to_string();
    assert!(
        e.contains("has not approved sending to llm.example.invalid:443"),
        "{e}"
    );
    assert!(e.contains("--allow-llm-host"), "{e}");
    // Listed by the host, the call is tried (and fails to connect, which is all this shows).
    m.set_python(PythonSetting {
        env: vec![("LOGOS_LLM_ALLOW_HOSTS".into(), "llm.example.invalid".into())],
        ..PythonSetting::default()
    });
    let e = m.report("llm:embed \"hi\"").unwrap_err().to_string();
    assert!(!e.contains("has not approved"), "{e}");
}
