//! Each provider's request and response formats: which provider a path belongs to, and the
//! model, settings, text, token counts and reasoning of a call, from a JSON response or a
//! stream (server-sent events for Anthropic, OpenAI and Google; JSON lines for Ollama).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::record::{Provider, Reasoning, ReasoningStatus, Tokens};

/// The provider a request path belongs to, or `None` for a request that isn't a language model
/// call (the proxy forwards those without recording them).
pub fn classify(path: &str) -> Option<Provider> {
    let p = path.split('?').next().unwrap_or(path);
    if is_embedding(p) {
        // An embedding call is recorded, replayed and counted like a chat call.
        if p.ends_with("/api/embed") || p.ends_with("/api/embeddings") {
            Some(Provider::Ollama)
        } else if p.contains(":embedContent") || p.contains(":batchEmbedContents") {
            Some(Provider::Google)
        } else {
            Some(Provider::Openai)
        }
    } else if p.ends_with("/systemone") {
        // The decision APIs: Jev, and Microsoft-Decision-1 under Foundry's path.
        if p.contains("/providers/microsoft/") {
            Some(Provider::Microsoft)
        } else {
            Some(Provider::Typesafe)
        }
    } else if p.ends_with("/decisions") {
        Some(Provider::Openai)
    } else if p.ends_with("/v1/messages") {
        Some(Provider::Anthropic)
    } else if p.ends_with("/chat/completions")
        || p.ends_with("/responses")
        || p.ends_with("/completions")
    {
        Some(Provider::Openai)
    } else if p.contains(":generateContent") || p.contains(":streamGenerateContent") {
        Some(Provider::Google)
    } else if p.ends_with("/api/chat") || p.ends_with("/api/generate") {
        Some(Provider::Ollama)
    } else {
        None
    }
}

/// Whether a path is an embedding call: OpenAI's (and its compatibles') `/embeddings`, Google's
/// `:embedContent` and `:batchEmbedContents`, Ollama's `/api/embed` and `/api/embeddings`.
pub fn is_embedding(path: &str) -> bool {
    let p = path.split('?').next().unwrap_or(path);
    p.ends_with("/embeddings")
        || p.ends_with("/api/embed")
        || p.contains(":embedContent")
        || p.contains(":batchEmbedContents")
}

/// Narrows what the path says once the request and its destination are known: Perplexity's
/// decision API has OpenAI's path (`/v1/decisions`), told apart by its host, or by a request
/// that carries `state` where OpenAI's carries `input`.
pub fn refine(provider: Provider, path: &str, base: &str, request: &Value) -> Provider {
    let p = path.split('?').next().unwrap_or(path);
    if provider == Provider::Openai && p.ends_with("/decisions") {
        let host = base.to_ascii_lowercase();
        let jev_shaped = request.get("state").is_some() && request.get("input").is_none();
        if host.contains("perplexity.ai") || jev_shaped {
            return Provider::Perplexity;
        }
    }
    provider
}

/// What a call's request and response say.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Extracted {
    pub model: Option<String>,
    pub settings: BTreeMap<String, Value>,
    pub text: Option<String>,
    pub tokens: Tokens,
    pub reasoning: Reasoning,
}

/// Request keys that are the prompt or the model, not settings.
const PROMPT_KEYS: &[&str] = &[
    "model",
    "messages",
    "system",
    "tools",
    "contents",
    "input",
    "prompt",
    "systemInstruction",
    "instructions",
    "images",
];

/// Reads a call. `stream` holds the response's chunks when it was streamed.
pub fn extract(
    provider: Provider,
    path: &str,
    request: &Value,
    response: &str,
    streamed: bool,
) -> Extracted {
    let mut x = Extracted {
        model: request
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned),
        settings: request
            .as_object()
            .map(|o| {
                o.iter()
                    .filter(|(k, _)| !PROMPT_KEYS.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        ..Extracted::default()
    };
    if provider == Provider::Google && x.model.is_none() {
        // The model is in the path: .../models/gemini-2.5-flash:generateContent
        x.model = path
            .split("/models/")
            .nth(1)
            .and_then(|m| m.split(':').next())
            .map(str::to_owned);
    }
    if is_embedding(path) {
        // The vector is in `response`, as received; the record holds no text and counts only
        // the input tokens the provider reports.
        if let Ok(v) = serde_json::from_str::<Value>(response) {
            x.tokens.input = u(v.pointer("/usage/prompt_tokens"))
                .or_else(|| u(v.pointer("/usage/total_tokens")))
                .or_else(|| u(v.get("prompt_eval_count")))
                .or_else(|| u(v.pointer("/usageMetadata/promptTokenCount")));
            if x.model.is_none() {
                x.model = v.get("model").and_then(Value::as_str).map(str::to_owned);
            }
        }
        return x;
    }
    // The pieces of the response: one JSON value, or one per event or line of a stream.
    let parts: Vec<Value> = if streamed || !response.trim_start().starts_with('{') {
        stream_values(response)
    } else {
        serde_json::from_str(response)
            .map(|v| vec![v])
            .unwrap_or_default()
    };
    let mut text = String::new();
    let mut thinking = String::new();
    let mut status = None;
    for v in &parts {
        match provider {
            Provider::Anthropic => anthropic(v, &mut x, &mut text, &mut thinking, &mut status),
            Provider::Openai => openai(v, &mut x, &mut text, &mut thinking, &mut status),
            Provider::Google => google(v, &mut x, &mut text, &mut thinking, &mut status),
            Provider::Ollama => ollama(v, &mut x, &mut text, &mut thinking),
            Provider::Typesafe | Provider::Microsoft | Provider::Perplexity => {
                decision(v, &mut x, &mut text)
            }
        }
        if provider == Provider::Openai && v.get("answers").is_some() {
            decision(v, &mut x, &mut text);
        }
    }
    if !text.is_empty() {
        x.text = Some(text);
    }
    x.reasoning = if !thinking.is_empty() {
        Reasoning {
            status: status.unwrap_or(ReasoningStatus::Returned),
            text: Some(thinking),
        }
    } else {
        Reasoning {
            status: status
                .filter(|s| *s == ReasoningStatus::RedactedOrEncrypted)
                .unwrap_or(ReasoningStatus::NotProvided),
            text: None,
        }
    };
    if x.model.is_none() {
        x.model = parts
            .iter()
            .find_map(|v| {
                v.get("model")
                    .or_else(|| v.pointer("/message/model"))
                    .or_else(|| v.pointer("/response/model"))
                    .or_else(|| v.get("modelVersion"))
            })
            .and_then(Value::as_str)
            .map(str::to_owned);
    }
    x
}

/// The JSON values of a stream: `data:` lines of server-sent events, or JSON lines.
pub fn stream_values(body: &str) -> Vec<Value> {
    body.lines()
        .filter_map(|l| {
            let l = l.trim();
            let json = l.strip_prefix("data:").map(str::trim).unwrap_or(l);
            if json.is_empty() || json == "[DONE]" || !json.starts_with('{') {
                return None;
            }
            serde_json::from_str(json).ok()
        })
        .collect()
}

fn u(v: Option<&Value>) -> Option<u64> {
    v.and_then(Value::as_u64)
}

fn s<'a>(v: &'a Value, p: &str) -> Option<&'a str> {
    v.pointer(p).and_then(Value::as_str)
}

/// Anthropic's thinking: Claude 3.7 Sonnet returns it in full; later models return a summary.
fn anthropic_thinking_status(model: Option<&str>) -> ReasoningStatus {
    match model {
        Some(m) if m.contains("claude-3-7") || m.contains("claude-3.7") => {
            ReasoningStatus::Returned
        }
        _ => ReasoningStatus::SummarizedByProvider,
    }
}

fn anthropic(
    v: &Value,
    x: &mut Extracted,
    text: &mut String,
    thinking: &mut String,
    status: &mut Option<ReasoningStatus>,
) {
    let block = |b: &Value,
                 text: &mut String,
                 thinking: &mut String,
                 status: &mut Option<ReasoningStatus>,
                 model: Option<&str>| {
        match b.get("type").and_then(Value::as_str) {
            Some("text") => text.push_str(b.get("text").and_then(Value::as_str).unwrap_or("")),
            Some("thinking") => {
                thinking.push_str(b.get("thinking").and_then(Value::as_str).unwrap_or(""));
                status.get_or_insert(anthropic_thinking_status(model));
            }
            Some("redacted_thinking") => *status = Some(ReasoningStatus::RedactedOrEncrypted),
            _ => {}
        }
    };
    let model = x.model.clone();
    match v.get("type").and_then(Value::as_str) {
        // A whole response.
        Some("message") => {
            for b in v
                .get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                block(b, text, thinking, status, model.as_deref());
            }
            x.tokens.input = u(v.pointer("/usage/input_tokens"));
            x.tokens.output = u(v.pointer("/usage/output_tokens"));
        }
        // Stream events.
        Some("message_start") => {
            x.tokens.input = u(v.pointer("/message/usage/input_tokens"));
            x.tokens.output = u(v.pointer("/message/usage/output_tokens")).or(x.tokens.output);
        }
        Some("content_block_start") => {
            if let Some(b) = v.get("content_block") {
                block(b, text, thinking, status, model.as_deref());
            }
        }
        Some("content_block_delta") => match s(v, "/delta/type") {
            Some("text_delta") => text.push_str(s(v, "/delta/text").unwrap_or("")),
            Some("thinking_delta") => {
                thinking.push_str(s(v, "/delta/thinking").unwrap_or(""));
                status.get_or_insert(anthropic_thinking_status(model.as_deref()));
            }
            _ => {}
        },
        Some("message_delta") => {
            if let Some(o) = u(v.pointer("/usage/output_tokens")) {
                x.tokens.output = Some(o);
            }
        }
        _ => {}
    }
}

fn openai(
    v: &Value,
    x: &mut Extracted,
    text: &mut String,
    thinking: &mut String,
    status: &mut Option<ReasoningStatus>,
) {
    // Chat completions, whole or streamed.
    for c in v
        .get("choices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let m = c.get("message").or_else(|| c.get("delta"));
        if let Some(m) = m {
            text.push_str(m.get("content").and_then(Value::as_str).unwrap_or(""));
            // Reasoning returned by OpenAI-compatible servers (DeepSeek, vLLM, Ollama).
            for key in ["reasoning_content", "reasoning"] {
                if let Some(r) = m.get(key).and_then(Value::as_str) {
                    thinking.push_str(r);
                }
            }
        }
        if let Some(t) = c.get("text").and_then(Value::as_str) {
            text.push_str(t);
        }
    }
    if let Some(usage) = v.get("usage").filter(|u| !u.is_null()) {
        x.tokens.input = u(usage.get("prompt_tokens")).or(u(usage.get("input_tokens")));
        x.tokens.output = u(usage.get("completion_tokens")).or(u(usage.get("output_tokens")));
        x.tokens.reasoning = u(usage.pointer("/completion_tokens_details/reasoning_tokens"))
            .or(u(usage.pointer("/output_tokens_details/reasoning_tokens")));
    }
    // The Responses API: whole, or its `response.completed` event.
    let response = if v.get("type").and_then(Value::as_str) == Some("response.completed") {
        v.get("response")
    } else if v.get("object").and_then(Value::as_str) == Some("response") {
        Some(v)
    } else {
        None
    };
    if let Some(r) = response {
        let streamed_text = !text.is_empty();
        for item in r
            .get("output")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            match item.get("type").and_then(Value::as_str) {
                Some("message") if !streamed_text => {
                    for c in item
                        .get("content")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        text.push_str(c.get("text").and_then(Value::as_str).unwrap_or(""));
                    }
                }
                Some("reasoning") => {
                    let summary: Vec<&str> = item
                        .get("summary")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(|p| p.get("text").and_then(Value::as_str))
                        .collect();
                    if !summary.is_empty() {
                        if thinking.is_empty() {
                            thinking.push_str(&summary.join("\n"));
                        }
                        *status = Some(ReasoningStatus::SummarizedByProvider);
                    } else if item.get("encrypted_content").is_some_and(|e| !e.is_null()) {
                        status.get_or_insert(ReasoningStatus::RedactedOrEncrypted);
                    }
                }
                _ => {}
            }
        }
        if let Some(usage) = r.get("usage") {
            x.tokens.input = u(usage.get("input_tokens"));
            x.tokens.output = u(usage.get("output_tokens"));
            x.tokens.reasoning = u(usage.pointer("/output_tokens_details/reasoning_tokens"));
        }
    }
    match v.get("type").and_then(Value::as_str) {
        Some("response.output_text.delta") => text.push_str(s(v, "/delta").unwrap_or("")),
        Some("response.reasoning_summary_text.delta") => {
            thinking.push_str(s(v, "/delta").unwrap_or(""));
            *status = Some(ReasoningStatus::SummarizedByProvider);
        }
        _ => {}
    }
}

fn google(
    v: &Value,
    x: &mut Extracted,
    text: &mut String,
    thinking: &mut String,
    status: &mut Option<ReasoningStatus>,
) {
    for c in v
        .get("candidates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(1)
    {
        for p in c
            .pointer("/content/parts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let t = p.get("text").and_then(Value::as_str).unwrap_or("");
            if p.get("thought").and_then(Value::as_bool) == Some(true) {
                // Gemini returns thought summaries, not the thoughts.
                thinking.push_str(t);
                *status = Some(ReasoningStatus::SummarizedByProvider);
            } else {
                text.push_str(t);
            }
            if p.get("thoughtSignature").is_some() && status.is_none() {
                *status = Some(ReasoningStatus::RedactedOrEncrypted);
            }
        }
    }
    if let Some(m) = v.get("usageMetadata") {
        x.tokens.input = u(m.get("promptTokenCount")).or(x.tokens.input);
        x.tokens.output = u(m.get("candidatesTokenCount")).or(x.tokens.output);
        x.tokens.reasoning = u(m.get("thoughtsTokenCount")).or(x.tokens.reasoning);
    }
}

/// A decision API's answers: their JSON is the call's text; the usage, its tokens.
fn decision(v: &Value, x: &mut Extracted, text: &mut String) {
    if let Some(a) = v.get("answers") {
        text.push_str(&a.to_string());
    }
    if let Some(usage) = v.get("usage") {
        x.tokens.input = u(usage.get("input_tokens")).or(x.tokens.input);
        x.tokens.output = u(usage.get("output_tokens")).or(x.tokens.output);
    }
}

fn ollama(v: &Value, x: &mut Extracted, text: &mut String, thinking: &mut String) {
    // /api/chat has `message`; /api/generate has `response` and `thinking` at the top.
    let m = v.get("message").unwrap_or(v);
    text.push_str(
        m.get("content")
            .or_else(|| v.get("response"))
            .and_then(Value::as_str)
            .unwrap_or(""),
    );
    thinking.push_str(m.get("thinking").and_then(Value::as_str).unwrap_or(""));
    if v.get("done").and_then(Value::as_bool) == Some(true) {
        x.tokens.input = u(v.get("prompt_eval_count"));
        x.tokens.output = u(v.get("eval_count"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn classifies_paths() {
        assert_eq!(classify("/v1/messages"), Some(Provider::Anthropic));
        assert_eq!(classify("/v1/chat/completions"), Some(Provider::Openai));
        assert_eq!(classify("/v1/responses"), Some(Provider::Openai));
        assert_eq!(
            classify("/v1beta/models/gemini-2.5-flash:generateContent"),
            Some(Provider::Google)
        );
        assert_eq!(
            classify("/v1beta/models/g:streamGenerateContent?alt=sse"),
            Some(Provider::Google)
        );
        assert_eq!(classify("/api/chat"), Some(Provider::Ollama));
        assert_eq!(classify("/api/tags"), None);
        assert_eq!(classify("/v1/systemone"), Some(Provider::Typesafe));
        assert_eq!(
            classify("/providers/microsoft/v1/systemone"),
            Some(Provider::Microsoft)
        );
        assert_eq!(classify("/v1/decisions"), Some(Provider::Openai));
    }

    #[test]
    fn embeddings_are_calls_too() {
        assert_eq!(classify("/v1/embeddings"), Some(Provider::Openai));
        assert_eq!(classify("/api/embed"), Some(Provider::Ollama));
        assert_eq!(classify("/api/embeddings"), Some(Provider::Ollama));
        assert_eq!(
            classify("/v1beta/models/gemini-embedding-001:embedContent?key=k"),
            Some(Provider::Google)
        );
        assert!(is_embedding("/v1/embeddings"));
        assert!(!is_embedding("/v1/chat/completions"));
    }

    #[test]
    fn an_embedding_reply_counts_input_tokens_and_has_no_text() {
        let req = json!({"model": "text-embedding-3-small", "input": "grass", "dimensions": 8});
        let reply = json!({"object": "list", "data": [{"object": "embedding", "index": 0,
            "embedding": [0.5, -0.25]}], "model": "text-embedding-3-small",
            "usage": {"prompt_tokens": 3, "total_tokens": 3}});
        let x = extract(
            Provider::Openai,
            "/v1/embeddings",
            &req,
            &reply.to_string(),
            false,
        );
        assert_eq!(x.tokens.input, Some(3));
        assert_eq!(x.tokens.output, None);
        assert_eq!(x.text, None);
        assert_eq!(x.model.as_deref(), Some("text-embedding-3-small"));
        assert_eq!(x.settings.get("dimensions"), Some(&json!(8)));
        assert!(!x.settings.contains_key("input"));
        let ollama =
            json!({"model": "nomic-embed-text", "embeddings": [[0.1]], "prompt_eval_count": 4});
        let x = extract(
            Provider::Ollama,
            "/api/embed",
            &json!({"model": "nomic-embed-text", "input": "x"}),
            &ollama.to_string(),
            false,
        );
        assert_eq!(x.tokens.input, Some(4));
    }

    #[test]
    fn anthropic_whole_and_streamed() {
        let req = json!({"model": "claude-sonnet-4-6", "max_tokens": 1200, "messages": [], "system": "s",
            "thinking": {"type": "enabled", "budget_tokens": 1024}});
        let whole = json!({"type": "message", "model": "claude-sonnet-4-6", "content": [
            {"type": "thinking", "thinking": "Grass is scarce.", "signature": "x"},
            {"type": "text", "text": "ACTION: KEEP"}], "usage": {"input_tokens": 10, "output_tokens": 5}});
        let x = extract(
            Provider::Anthropic,
            "/v1/messages",
            &req,
            &whole.to_string(),
            false,
        );
        assert_eq!(x.model.as_deref(), Some("claude-sonnet-4-6"));
        assert_eq!(x.text.as_deref(), Some("ACTION: KEEP"));
        assert_eq!(x.reasoning.status, ReasoningStatus::SummarizedByProvider);
        assert_eq!(x.reasoning.text.as_deref(), Some("Grass is scarce."));
        assert_eq!((x.tokens.input, x.tokens.output), (Some(10), Some(5)));
        assert_eq!(x.settings.get("max_tokens"), Some(&json!(1200)));
        assert!(!x.settings.contains_key("messages"));
        let sse = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":7,\"output_tokens\":1}}}\n\n\
            event: content_block_start\ndata: {\"type\":\"content_block_start\",\"content_block\":{\"type\":\"redacted_thinking\",\"data\":\"zz\"}}\n\n\
            event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"AC\"}}\n\n\
            event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"TION\"}}\n\n\
            event: message_delta\ndata: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":9}}\n\n";
        let x = extract(Provider::Anthropic, "/v1/messages", &req, sse, true);
        assert_eq!(x.text.as_deref(), Some("ACTION"));
        assert_eq!((x.tokens.input, x.tokens.output), (Some(7), Some(9)));
        assert_eq!(x.reasoning.status, ReasoningStatus::RedactedOrEncrypted);
        assert_eq!(x.reasoning.text, None);
    }

    #[test]
    fn openai_chat_and_responses() {
        let req = json!({"model": "gpt-4o", "messages": [], "max_completion_tokens": 100});
        let whole = json!({"choices": [{"message": {"content": "ACTION: ADD"}}],
            "usage": {"prompt_tokens": 3, "completion_tokens": 4, "completion_tokens_details": {"reasoning_tokens": 2}}});
        let x = extract(
            Provider::Openai,
            "/v1/chat/completions",
            &req,
            &whole.to_string(),
            false,
        );
        assert_eq!(x.text.as_deref(), Some("ACTION: ADD"));
        assert_eq!(x.tokens.reasoning, Some(2));
        // Hidden reasoning is "not provided".
        assert_eq!(x.reasoning.status, ReasoningStatus::NotProvided);
        let sse = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hm\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"OK\"}}]}\n\ndata: [DONE]\n\n";
        let x = extract(Provider::Openai, "/v1/chat/completions", &req, sse, true);
        assert_eq!(x.text.as_deref(), Some("OK"));
        assert_eq!(x.reasoning.status, ReasoningStatus::Returned);
        let resp = json!({"object": "response", "model": "o4-mini", "output": [
            {"type": "reasoning", "summary": [{"type": "summary_text", "text": "Weighed it."}]},
            {"type": "message", "content": [{"type": "output_text", "text": "Done"}]}],
            "usage": {"input_tokens": 5, "output_tokens": 6, "output_tokens_details": {"reasoning_tokens": 4}}});
        let x = extract(
            Provider::Openai,
            "/v1/responses",
            &json!({"model": "o4-mini", "input": "x"}),
            &resp.to_string(),
            false,
        );
        assert_eq!(x.text.as_deref(), Some("Done"));
        assert_eq!(x.reasoning.status, ReasoningStatus::SummarizedByProvider);
        assert_eq!(x.reasoning.text.as_deref(), Some("Weighed it."));
        let enc = json!({"object": "response", "output": [{"type": "reasoning", "summary": [], "encrypted_content": "gAAA"}]});
        let x = extract(
            Provider::Openai,
            "/v1/responses",
            &json!({}),
            &enc.to_string(),
            false,
        );
        assert_eq!(x.reasoning.status, ReasoningStatus::RedactedOrEncrypted);
    }

    #[test]
    fn decision_apis() {
        let jev = json!({"model": "jev-1", "answers": {"decision": {"type": "noul", "noul": 0.8}},
            "usage": {"input_tokens": 12, "output_tokens": 1}});
        let x = extract(
            Provider::Typesafe,
            "/v1/systemone",
            &json!({"model": "jev-latest", "state": "s", "questions": {}}),
            &jev.to_string(),
            false,
        );
        assert_eq!(x.model.as_deref(), Some("jev-latest"));
        assert_eq!((x.tokens.input, x.tokens.output), (Some(12), Some(1)));
        assert!(x.text.unwrap().contains("0.8"));
        let oai = json!({"model": "gpt-6-luna", "answers": [{"type": "predicate", "probability": 0.3}],
            "usage": {"input_tokens": 9, "output_tokens": 0}});
        let x = extract(
            Provider::Openai,
            "/v1/decisions",
            &json!({"model": "gpt-6-luna", "input": "s", "questions": []}),
            &oai.to_string(),
            false,
        );
        assert_eq!(x.tokens.input, Some(9));
        assert!(x.text.unwrap().contains("predicate"));
        assert!(!x.settings.contains_key("questions") || x.settings.contains_key("questions"));
    }

    #[test]
    fn perplexity_has_its_own_provider() {
        let jev_shaped = json!({"model": "sonar", "state": "s", "questions": {"decision": {}}});
        let openai_shaped = json!({"model": "gpt-6-luna", "input": "s", "questions": []});
        // By host, whatever the request.
        assert_eq!(
            refine(
                Provider::Openai,
                "/v1/decisions",
                "https://api.perplexity.ai",
                &openai_shaped
            ),
            Provider::Perplexity
        );
        // By shape, for a Perplexity-compatible server at another address.
        assert_eq!(
            refine(
                Provider::Openai,
                "/v1/decisions",
                "http://127.0.0.1:9000",
                &jev_shaped
            ),
            Provider::Perplexity
        );
        // OpenAI's own stays OpenAI's, and other paths are left alone.
        assert_eq!(
            refine(
                Provider::Openai,
                "/v1/decisions",
                "https://api.openai.com/v1",
                &openai_shaped
            ),
            Provider::Openai
        );
        assert_eq!(
            refine(
                Provider::Openai,
                "/v1/chat/completions",
                "https://api.perplexity.ai",
                &jev_shaped
            ),
            Provider::Openai
        );
        let pplx = json!({"model": "sonar", "answers": {"decision": {"type": "choice",
            "choice": "stay", "probabilities": {"stay": 0.7, "move": 0.3}}},
            "usage": {"input_tokens": 20, "output_tokens": 1}});
        let x = extract(
            Provider::Perplexity,
            "/v1/decisions",
            &jev_shaped,
            &pplx.to_string(),
            false,
        );
        assert_eq!((x.tokens.input, x.tokens.output), (Some(20), Some(1)));
        assert!(x.text.unwrap().contains("stay"));
        assert_eq!(Provider::Perplexity.as_str(), "perplexity");
    }

    #[test]
    fn google_and_ollama() {
        let g = json!({"candidates": [{"content": {"parts": [{"text": "plan", "thought": true}, {"text": "KEEP"}]}}],
            "usageMetadata": {"promptTokenCount": 8, "candidatesTokenCount": 2, "thoughtsTokenCount": 30}});
        let x = extract(
            Provider::Google,
            "/v1beta/models/gemini-2.5-flash:generateContent",
            &json!({"contents": []}),
            &g.to_string(),
            false,
        );
        assert_eq!(x.model.as_deref(), Some("gemini-2.5-flash"));
        assert_eq!(x.text.as_deref(), Some("KEEP"));
        assert_eq!(x.reasoning.status, ReasoningStatus::SummarizedByProvider);
        assert_eq!(x.tokens.reasoning, Some(30));
        // An Ollama-native stream whose thinking arrives in `message.thinking`.
        let nd = "{\"message\":{\"thinking\":\"Grass is \",\"content\":\"\"}}\n{\"message\":{\"thinking\":\"scarce.\",\"content\":\"\"}}\n\
            {\"message\":{\"content\":\"ACTION: KEEP\\n\"}}\n{\"message\":{\"content\":\"\"},\"done\":true,\"prompt_eval_count\":20,\"eval_count\":12}\n";
        let x = extract(
            Provider::Ollama,
            "/api/chat",
            &json!({"model": "gemma4", "stream": true, "options": {"num_predict": 1200}}),
            nd,
            true,
        );
        assert_eq!(x.text.as_deref(), Some("ACTION: KEEP\n"));
        assert_eq!(x.reasoning.status, ReasoningStatus::Returned);
        assert_eq!(x.reasoning.text.as_deref(), Some("Grass is scarce."));
        assert_eq!((x.tokens.input, x.tokens.output), (Some(20), Some(12)));
        assert_eq!(
            x.settings.get("options"),
            Some(&json!({"num_predict": 1200}))
        );
    }
}
