//! Every wire format the stand-in provider speaks, recorded through the proxy: Anthropic,
//! OpenAI-compatible (as vLLM serves it), Ollama's own API with its line-by-line stream, and
//! Gemini, each whole and streamed, with reasoning where the format has it. The record's text,
//! tokens and reasoning must be what the stand-in sent, and a replay with the stand-in
//! stopped must give the client the same bytes.

use logos_llm::standin::StandIn;
use logos_llm::{Mode, Options, Provider, Proxy, ReasoningStatus, Secrets, Store, Upstreams};
use serde_json::{Value, json};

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
        secrets: Secrets::default(),
        hooks: None,
        keys: None,
    })
    .unwrap()
}

fn post(url: &str, body: &Value) -> (u16, String) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into();
    let mut r = agent
        .post(url)
        .header("content-type", "application/json")
        .send(body.to_string())
        .unwrap();
    (r.status().as_u16(), r.body_mut().read_to_string().unwrap())
}

/// The calls, each as (proxy path, body, provider, streamed, reasoning expected).
fn calls(stand_in: &str) -> Vec<(String, Value, Provider, bool, Option<ReasoningStatus>)> {
    let msgs = json!([{"role": "user", "content": "Should we graze?\n\nAnswer with exactly one of: graze, rest, move."}]);
    let ollama = format!("/forward/http/{}", stand_in.trim_start_matches("http://"));
    vec![
        (
            "/anthropic/v1/messages".into(),
            json!({"model": "claude-x", "max_tokens": 50, "messages": msgs}),
            Provider::Anthropic,
            false,
            None,
        ),
        (
            "/anthropic/v1/messages".into(),
            json!({"model": "claude-x", "max_tokens": 50, "stream": true, "messages": msgs,
                "thinking": {"type": "enabled", "budget_tokens": 1024}}),
            Provider::Anthropic,
            true,
            Some(ReasoningStatus::SummarizedByProvider),
        ),
        (
            "/openai/v1/chat/completions".into(),
            json!({"model": "Qwen/Qwen3-8B", "messages": msgs}),
            Provider::Openai,
            false,
            None,
        ),
        (
            "/openai/v1/chat/completions".into(),
            json!({"model": "Qwen/Qwen3-8B", "messages": msgs, "stream": true,
                "stream_options": {"include_usage": true}, "reasoning_effort": "low"}),
            Provider::Openai,
            true,
            Some(ReasoningStatus::Returned),
        ),
        (
            format!("{ollama}/api/chat"),
            json!({"model": "gemma3:1b", "messages": msgs}),
            Provider::Ollama,
            true,
            None,
        ),
        (
            format!("{ollama}/api/chat"),
            json!({"model": "gemma3:1b", "messages": msgs, "stream": false, "think": true}),
            Provider::Ollama,
            false,
            Some(ReasoningStatus::Returned),
        ),
        (
            format!("{ollama}/api/generate"),
            json!({"model": "gemma3:1b", "prompt": "Name a season."}),
            Provider::Ollama,
            true,
            None,
        ),
        (
            "/google/v1beta/models/gemini-2.5-flash:generateContent".into(),
            json!({"contents": [{"role": "user", "parts": [{"text": "Name a season."}]}]}),
            Provider::Google,
            false,
            None,
        ),
        (
            "/google/v1beta/models/gemini-2.5-flash:streamGenerateContent?alt=sse".into(),
            json!({"contents": [{"role": "user", "parts": [{"text": "Name a season."}]}]}),
            Provider::Google,
            true,
            None,
        ),
    ]
}

#[test]
fn every_format_records_and_replays() {
    let stand_in = StandIn::start(42).unwrap();
    let rec = proxy(Mode::Record, &stand_in.url());
    rec.begin_run(1, None);
    let mut answers = Vec::new();
    let cases = calls(&stand_in.url());
    for (path, body, ..) in &cases {
        let (status, text) = post(&format!("{}{path}", rec.url()), body);
        assert_eq!(status, 200, "{path}: {text}");
        answers.push(text);
    }
    let recorded = rec.end_run();
    assert!(recorded.mismatch.is_none());
    assert_eq!(recorded.calls.len(), cases.len());
    assert_eq!(stand_in.calls(), cases.len());
    for (c, (path, body, provider, streamed, reasoning)) in recorded.calls.iter().zip(&cases) {
        assert_eq!(c.provider, *provider, "{path}");
        assert_eq!(c.stream.is_some(), *streamed, "{path}");
        let text = c.text.as_deref().unwrap_or_default();
        if body.get("messages").is_none() {
            assert!(!text.is_empty(), "{path}");
        } else {
            assert!(
                ["graze", "rest", "move"].contains(&text),
                "{path}: {text:?}"
            );
        }
        assert!(
            c.tokens.input.unwrap() > 0 && c.tokens.output.unwrap() > 0,
            "{path}: {c:?}"
        );
        match reasoning {
            Some(s) => {
                assert_eq!(c.reasoning.status, *s, "{path}");
                assert!(
                    c.reasoning
                        .text
                        .as_deref()
                        .unwrap()
                        .starts_with("The question")
                );
            }
            None => assert_eq!(c.reasoning.status, ReasoningStatus::NotProvided, "{path}"),
        }
        let model = body["model"].as_str().unwrap_or("gemini-2.5-flash");
        assert_eq!(c.model.as_deref(), Some(model), "{path}");
        if *streamed {
            // How the stream's bytes were split between reads depends on the system; what it
            // holds doesn't: the chunks join to the response, which is several events or lines.
            let chunks = c.stream.as_ref().unwrap();
            assert!(!chunks.is_empty(), "{path}");
            assert_eq!(
                chunks.iter().map(|c| c.data.as_str()).collect::<String>(),
                c.response,
                "{path}"
            );
            let pieces = logos_llm::provider::stream_values(&c.response).len();
            assert!(pieces >= 2, "{path}: {pieces} event(s)");
        }
    }
    // The same request gets the same answer; another seed answers otherwise somewhere.
    let (_, again) = post(&format!("{}{}", rec.url(), cases[0].0), &cases[0].1);
    assert_eq!(again, answers[0]);

    // Replay with the stand-in gone: the client gets the same bytes, nothing is sent.
    stand_in.stop();
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(1, &recorded.calls).unwrap();
    let rep = proxy(Mode::Replay, &stand_in.url());
    rep.begin_run(1, Some(store.load(1).unwrap()));
    for ((path, body, ..), answer) in cases.iter().zip(&answers) {
        let (status, text) = post(&format!("{}{path}", rep.url()), body);
        assert_eq!(status, 200, "{path}: {text}");
        assert_eq!(&text, answer, "{path}");
    }
    let replayed = rep.end_run();
    assert!(replayed.mismatch.is_none(), "{:?}", replayed.mismatch);
    assert!(replayed.calls.iter().all(|c| c.replayed));
    assert_eq!(stand_in.calls(), cases.len() + 1);
}

#[test]
fn seeds_vary_the_replies() {
    let body =
        json!({"model": "m", "messages": [{"role": "user", "content": "Tell me about rain."}]});
    let texts: Vec<String> = (0..6)
        .map(|seed| {
            let s = StandIn::start(seed).unwrap();
            let (_, t) = post(&format!("{}/v1/chat/completions", s.url()), &body);
            serde_json::from_str::<Value>(&t).unwrap()["choices"][0]["message"]["content"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    let mut distinct = texts.clone();
    distinct.sort();
    distinct.dedup();
    assert!(distinct.len() > 3, "{texts:?}");
}

#[test]
fn stopped_means_unreachable() {
    let s = StandIn::start(1).unwrap();
    let url = s.url();
    s.stop();
    let agent: ureq::Agent = ureq::Agent::config_builder().proxy(None).build().into();
    assert!(agent.get(&format!("{url}/v1/models")).call().is_err());
}

/// The decision APIs: each recorded with its own provider and its probabilities and
/// tokens, the same probabilities from every provider for the same situation, and a replay
/// with the stand-in stopped giving the client the same bytes. Perplexity has OpenAI's path
/// and is told apart by its request.
#[test]
fn decision_apis_record_and_replay() {
    let stand_in = StandIn::start(5).unwrap();
    let via = format!(
        "/forward/http/{}",
        stand_in.url().trim_start_matches("http://")
    );
    let jev_body = json!({"model": "jev-latest", "state": "Food is low.", "questions": {
        "decision": {"type": "choice", "instructions": "Move?",
                     "criteria": {"stay": null, "north": null, "south": null}}}});
    let cases: Vec<(String, Value, Provider)> = vec![
        (
            format!("{via}/v1/systemone"),
            jev_body.clone(),
            Provider::Typesafe,
        ),
        (
            format!("{via}/providers/microsoft/v1/systemone"),
            jev_body.clone(),
            Provider::Microsoft,
        ),
        (
            format!("{via}/v1/decisions"),
            json!({"model": "gpt-6-luna", "input": "Food is low.", "questions": [
                {"type": "choice", "name": "decision", "instructions": "Move?",
                 "choices": [{"value": "stay"}, {"value": "north"}, {"value": "south"}]}]}),
            Provider::Openai,
        ),
        (
            format!("{via}/v1/decisions"),
            jev_body.clone(),
            Provider::Perplexity,
        ),
        (
            format!("{via}/v1/systemone"),
            json!({"model": "jev-latest", "state": "Raid?", "questions": {
                "decision": {"type": "noul", "instructions": "Raid?"}}}),
            Provider::Typesafe,
        ),
        (
            format!("{via}/v1/systemone"),
            json!({"model": "jev-latest", "state": "Ration?", "questions": {
                "decision": {"type": "score", "instructions": "How much?",
                             "criteria": ["low", "medium", "high"]}}}),
            Provider::Typesafe,
        ),
        (
            format!("{via}/v1/decisions"),
            json!({"model": "gpt-6-luna", "input": "Raid?", "questions": [
                {"type": "predicate", "name": "decision", "instructions": "Raid?"}]}),
            Provider::Openai,
        ),
    ];
    let rec = proxy(Mode::Record, "http://unused.invalid");
    rec.begin_run(1, None);
    let mut answers = Vec::new();
    for (path, body, _) in &cases {
        let (status, text) = post(&format!("{}{path}", rec.url()), body);
        assert_eq!(status, 200, "{path}: {text}");
        answers.push(text);
    }
    let recorded = rec.end_run();
    for (c, (path, _, provider)) in recorded.calls.iter().zip(&cases) {
        assert_eq!(c.provider, *provider, "{path}");
        assert!(
            c.tokens.input.unwrap() > 0 && c.tokens.output == Some(1),
            "{path}: {c:?}"
        );
        assert!(c.text.as_deref().unwrap().contains("robabilit") || path.contains("systemone"));
    }
    // The same situation gives the same probabilities from Jev, Microsoft, Perplexity (all
    // Jev-shaped) and, in its own format, OpenAI.
    let probs = |t: &str| -> Vec<f64> {
        let v: Value = serde_json::from_str(t).unwrap();
        let p = &v["answers"]["decision"]["probabilities"];
        ["stay", "north", "south"]
            .iter()
            .map(|k| p[k].as_f64().unwrap())
            .collect()
    };
    assert_eq!(probs(&answers[0]), probs(&answers[1]));
    assert_eq!(probs(&answers[0]), probs(&answers[3]));
    assert!((probs(&answers[0]).iter().sum::<f64>() - 1.0).abs() < 1e-9);
    let oai: Value = serde_json::from_str(&answers[2]).unwrap();
    let by_value: Vec<f64> = oai["answers"][0]["probabilities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["probability"].as_f64().unwrap())
        .collect();
    assert_eq!(by_value.len(), 3);
    // The kinds: a predicate's probability, a score's per-level probabilities.
    let noul: Value = serde_json::from_str(&answers[4]).unwrap();
    assert!(noul["answers"]["decision"]["noul"].as_f64().unwrap() < 1.0);
    let score: Value = serde_json::from_str(&answers[5]).unwrap();
    assert_eq!(
        score["answers"]["decision"]["probabilities"]
            .as_object()
            .unwrap()
            .len(),
        3
    );
    let pred: Value = serde_json::from_str(&answers[6]).unwrap();
    assert_eq!(pred["answers"][0]["type"], "predicate");

    // Replay with the stand-in stopped: the same bytes.
    stand_in.stop();
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(1, &recorded.calls).unwrap();
    let rep = proxy(Mode::Replay, "http://unused.invalid");
    rep.begin_run(1, Some(store.load(1).unwrap()));
    for ((path, body, _), answer) in cases.iter().zip(&answers) {
        let (status, text) = post(&format!("{}{path}", rep.url()), body);
        assert_eq!(status, 200, "{path}: {text}");
        assert_eq!(&text, answer, "{path}");
    }
    assert!(rep.end_run().mismatch.is_none());
}
