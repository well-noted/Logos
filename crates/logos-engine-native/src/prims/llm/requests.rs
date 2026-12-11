//! The calls in each provider's format: the chat and decision requests built, and the replies
//! read.

use super::*;

/// What a call asks for besides text.
#[derive(Debug, Clone)]
pub(super) enum Format {
    Text,
    /// Any JSON (`llm:chat-json`).
    Json,
    /// JSON with this (normalized) schema.
    Schema(J),
}

/// One chat call: system messages before the history for this call only, the prompt sent,
/// and the reply's format.
pub(super) struct Ask {
    pub(super) system: Vec<String>,
    pub(super) prompt: String,
    pub(super) format: Format,
}

/// What a provider answered.
#[derive(Debug, Default)]
pub(super) struct Reply {
    pub(super) text: String,
    pub(super) thinking: String,
    pub(super) usage: Usage,
    /// The decision's answers (TypeSafe).
    pub(super) answers: Option<J>,
    /// An embedding call's vector.
    pub(super) vector: Vec<f64>,
}

/// A request ready to send.
pub(super) struct Request {
    pub(super) url: String,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body: J,
}

pub(super) const CHOOSE_SYSTEM: &str = "You are a decision-making assistant. When given options, choose EXACTLY one option from the list. Reply with a JSON object of the form {\"choice\": \"<option>\"} where <option> is copied exactly as written. No explanation, no extra keys, no extra text.";

pub(super) const JSON_SYSTEM: &str =
    "Respond with valid JSON only. No prose, no markdown code fences.";

pub(super) fn message(role: &str, content: &str) -> J {
    jobj([("role", jstr(role)), ("content", jstr(content))])
}

/// The text of a history entry's content, which `llm:set-history` lets be any value.
pub(super) fn content_text(world: &crate::world::World, v: &Value) -> String {
    match v {
        Value::String(s) => s.to_string(),
        other => dump(world, other, false),
    }
}

/// Builds a chat request in the provider's format (NetLogo 7.0.4 with the extension sends
/// exactly these fields).
pub(super) fn chat_request(
    s: &Settings,
    p: Provider,
    key: Option<&str>,
    history: &[(String, String)],
    ask: &Ask,
) -> Request {
    let model = s.model(p);
    let base = s.base_url(p);
    let temperature = s.number("temperature").unwrap_or(0.7);
    let explicit_max = s.number("max_tokens");
    let max_tokens = explicit_max.unwrap_or(p.default_max_tokens());
    let mut systems: Vec<String> = ask.system.clone();
    let mut turns: Vec<(&str, &str)> = Vec::new();
    for (role, content) in history {
        if role == "system" {
            systems.push(content.clone());
        } else {
            turns.push((role, content));
        }
    }
    turns.push(("user", &ask.prompt));
    let auth = |name: &str, value: String| -> Vec<(String, String)> {
        key.map(|_| vec![(name.to_owned(), value)])
            .unwrap_or_default()
    };
    match p.wire() {
        Wire::Openai => {
            let system_role = if p == Provider::Openai {
                "developer"
            } else {
                "system"
            };
            // The system messages come first, in order, then the turns: the history's own
            // system entries keep their places among themselves.
            let mut messages: Vec<J> = Vec::new();
            for sys in &ask.system {
                messages.push(message(system_role, sys));
            }
            for (role, content) in history {
                let role = if role == "system" { system_role } else { role };
                messages.push(message(role, content));
            }
            messages.push(message("user", &ask.prompt));
            let reasoning = s.thinking || (p == Provider::Openai && openai_reasoning(&model));
            let mut body = vec![
                ("model".to_owned(), jstr(&model)),
                ("messages".to_owned(), J::Array(messages)),
            ];
            if reasoning {
                body.push((
                    "max_completion_tokens".into(),
                    jnum(explicit_max.unwrap_or(4000.0)),
                ));
                if let Some(e) = &s.effort {
                    body.push(("reasoning_effort".into(), jstr(e)));
                }
            } else {
                body.push(("max_tokens".into(), jnum(max_tokens)));
                body.push(("temperature".into(), jnum(temperature)));
            }
            match &ask.format {
                Format::Text => {}
                Format::Json => body.push((
                    "response_format".into(),
                    jobj([("type", jstr("json_object"))]),
                )),
                Format::Schema(schema) => body.push((
                    "response_format".into(),
                    jobj([
                        ("type", jstr("json_schema")),
                        (
                            "json_schema",
                            jobj([
                                ("name", jstr("netlogo_schema")),
                                ("strict", J::Bool(true)),
                                ("schema", schema.clone()),
                            ]),
                        ),
                    ]),
                )),
            }
            let k = key.unwrap_or_default();
            Request {
                url: format!("{base}/chat/completions"),
                headers: auth("Authorization", format!("Bearer {k}")),
                body: jobj(body),
            }
        }
        Wire::Anthropic => {
            let messages = turns.iter().map(|(r, c)| message(r, c)).collect();
            let mut body = vec![
                ("model".to_owned(), jstr(&model)),
                ("messages".to_owned(), J::Array(messages)),
                ("max_tokens".to_owned(), jnum(max_tokens)),
            ];
            if !s.thinking && anthropic_temperature(&model) {
                body.push(("temperature".into(), jnum(temperature)));
            }
            // Anthropic takes one system text: the first.
            if let Some(sys) = systems.first() {
                body.push(("system".into(), jstr(sys)));
            }
            if s.thinking {
                body.push(("thinking".into(), jobj([("type", jstr("adaptive"))])));
            }
            let mut output = Vec::new();
            if let Some(e) = &s.effort {
                output.push(("effort".to_owned(), jstr(e)));
            }
            if let Format::Schema(schema) = &ask.format {
                output.push((
                    "format".to_owned(),
                    jobj([("type", jstr("json_schema")), ("schema", schema.clone())]),
                ));
            }
            if !output.is_empty() {
                body.push(("output_config".into(), jobj(output)));
            }
            let mut headers = auth("x-api-key", key.unwrap_or_default().to_owned());
            headers.push(("anthropic-version".into(), "2023-06-01".into()));
            Request {
                url: format!("{base}/messages"),
                headers,
                body: jobj(body),
            }
        }
        Wire::Gemini => {
            let contents = turns
                .iter()
                .map(|(r, c)| {
                    let role = if *r == "assistant" { "model" } else { r };
                    jobj([
                        ("role", jstr(role)),
                        ("parts", J::Array(vec![jobj([("text", jstr(c))])])),
                    ])
                })
                .collect();
            let mut body = vec![("contents".to_owned(), J::Array(contents))];
            if !systems.is_empty() {
                body.push((
                    "systemInstruction".into(),
                    jobj([(
                        "parts",
                        J::Array(vec![jobj([("text", jstr(&systems.join("\n\n")))])]),
                    )]),
                ));
            }
            let mut config = vec![
                ("temperature".to_owned(), jnum(temperature)),
                ("maxOutputTokens".to_owned(), jnum(max_tokens)),
            ];
            match &ask.format {
                Format::Text => {}
                Format::Json => {
                    config.push(("responseMimeType".into(), jstr("application/json")));
                }
                Format::Schema(schema) => {
                    config.push(("responseMimeType".into(), jstr("application/json")));
                    config.push(("responseJsonSchema".into(), schema.clone()));
                }
            }
            if s.thinking {
                let budget = s
                    .budget
                    .map(|b| vec![("thinkingBudget".to_owned(), jnum(b))])
                    .unwrap_or_default();
                config.push(("thinkingConfig".into(), jobj(budget)));
            }
            body.push(("generationConfig".into(), jobj(config)));
            let url = match key {
                Some(k) => format!("{base}/models/{model}:generateContent?key={k}"),
                None => format!("{base}/models/{model}:generateContent"),
            };
            Request {
                url,
                headers: Vec::new(),
                body: jobj(body),
            }
        }
        Wire::Ollama => {
            let mut messages: Vec<J> = systems.iter().map(|s| message("system", s)).collect();
            messages.extend(turns.iter().map(|(r, c)| message(r, c)));
            let mut body = vec![
                ("model".to_owned(), jstr(&model)),
                ("messages".to_owned(), J::Array(messages)),
                ("stream".to_owned(), J::Bool(false)),
            ];
            match &ask.format {
                Format::Text => {}
                Format::Json => body.push(("format".into(), jstr("json"))),
                Format::Schema(schema) => body.push(("format".into(), schema.clone())),
            }
            if s.thinking {
                body.push(("think".into(), J::Bool(true)));
            }
            body.push((
                "options".into(),
                jobj([
                    ("temperature", jnum(temperature)),
                    ("num_predict", jnum(max_tokens)),
                ]),
            ));
            Request {
                url: format!("{base}/api/chat"),
                headers: Vec::new(),
                body: jobj(body),
            }
        }
        Wire::Decisions => unreachable!("decisions have their own request"),
    }
}

/// A decision's question, as TypeSafe's API takes it.
#[derive(Debug, Clone)]
pub(super) enum Spec {
    Choice(Vec<String>),
    Score(Vec<String>),
    YesNo,
}

pub(super) fn decision_request(
    s: &Settings,
    key: Option<&str>,
    state: &str,
    spec: &Spec,
) -> Request {
    let p = Provider::Typesafe;
    let question = match spec {
        Spec::YesNo => jobj([
            ("type", jstr("noul")),
            (
                "instructions",
                jstr(
                    "Answer the question or judge the statement in the state: yes (true) or no (false).",
                ),
            ),
        ]),
        Spec::Choice(options) => jobj([
            ("type", jstr("choice")),
            (
                "instructions",
                jstr("Choose the option that best fits the state."),
            ),
            (
                "criteria",
                jobj(options.iter().map(|o| (o.clone(), J::Null))),
            ),
        ]),
        Spec::Score(levels) => jobj([
            ("type", jstr("score")),
            ("instructions", jstr("Rate the state on these levels.")),
            (
                "criteria",
                J::Array(levels.iter().map(|l| jstr(l)).collect()),
            ),
        ]),
    };
    let body = jobj([
        ("model", jstr(&s.model(p))),
        ("state", jstr(state)),
        ("questions", jobj([("decision", question)])),
    ]);
    Request {
        url: format!("{}/v1/systemone", s.base_url(p)),
        headers: key
            .map(|k| vec![("Authorization".to_owned(), format!("Bearer {k}"))])
            .unwrap_or_default(),
        body,
    }
}

/// Reads a provider's reply.
pub(super) fn read_reply(p: Provider, body: &str) -> std::result::Result<Reply, String> {
    let bad = |why: &str| {
        format!(
            "Failed to parse {} response: {why}\nResponse: {body}",
            p.name()
        )
    };
    let v = parse(body).map_err(|e| bad(&e))?;
    let n = |v: Option<&J>| v.and_then(J::as_f64).unwrap_or(0.0);
    let mut r = Reply {
        usage: Usage {
            calls: 1.0,
            ..Usage::default()
        },
        ..Reply::default()
    };
    match p.wire() {
        Wire::Openai => {
            let msg = v
                .get("choices")
                .and_then(J::as_array)
                .and_then(|c| c.first())
                .and_then(|c| c.get("message"))
                .ok_or_else(|| bad("key not found: choices"))?;
            r.text = msg.get("content").and_then(J::as_str).unwrap_or("").into();
            r.thinking = msg
                .get("reasoning_content")
                .or_else(|| msg.get("reasoning"))
                .and_then(J::as_str)
                .unwrap_or("")
                .into();
            // DeepSeek-R1 on Together AI puts its reasoning in the text, in <think> tags.
            if r.thinking.is_empty()
                && let Some(rest) = r.text.trim_start().strip_prefix("<think>")
                && let Some((thought, answer)) = rest.split_once("</think>")
            {
                r.thinking = thought.trim().to_owned();
                r.text = answer.trim().to_owned();
            }
            if let Some(u) = v.get("usage") {
                r.usage.input = n(u.get("prompt_tokens"));
                r.usage.output = n(u.get("completion_tokens"));
                r.usage.total = u
                    .get("total_tokens")
                    .and_then(J::as_f64)
                    .unwrap_or(r.usage.input + r.usage.output);
                r.usage.reasoning = n(u
                    .get("completion_tokens_details")
                    .and_then(|d| d.get("reasoning_tokens")));
                r.usage.cache_read = n(u
                    .get("prompt_tokens_details")
                    .and_then(|d| d.get("cached_tokens")));
                r.usage.cost = u.get("cost").and_then(J::as_f64);
            }
        }
        Wire::Anthropic => {
            let blocks = v
                .get("content")
                .and_then(J::as_array)
                .ok_or_else(|| bad("key not found: content"))?;
            for b in blocks {
                match b.get("type").and_then(J::as_str) {
                    Some("text") => r
                        .text
                        .push_str(b.get("text").and_then(J::as_str).unwrap_or("")),
                    Some("thinking") => r
                        .thinking
                        .push_str(b.get("thinking").and_then(J::as_str).unwrap_or("")),
                    _ => {}
                }
            }
            if let Some(u) = v.get("usage") {
                r.usage.cache_write = n(u.get("cache_creation_input_tokens"));
                r.usage.cache_read = n(u.get("cache_read_input_tokens"));
                r.usage.input = n(u.get("input_tokens")) + r.usage.cache_write + r.usage.cache_read;
                r.usage.output = n(u.get("output_tokens"));
                r.usage.total = r.usage.input + r.usage.output;
            }
        }
        Wire::Gemini => {
            let parts = v
                .get("candidates")
                .and_then(J::as_array)
                .and_then(|c| c.first())
                .and_then(|c| c.get("content"))
                .and_then(|c| c.get("parts"))
                .and_then(J::as_array)
                .ok_or_else(|| bad("key not found: candidates"))?;
            for part in parts {
                let text = part.get("text").and_then(J::as_str).unwrap_or("");
                if part.get("thought") == Some(&J::Bool(true)) {
                    r.thinking.push_str(text);
                } else {
                    r.text.push_str(text);
                }
            }
            if let Some(u) = v.get("usageMetadata") {
                r.usage.input = n(u.get("promptTokenCount"));
                r.usage.reasoning = n(u.get("thoughtsTokenCount"));
                r.usage.output = n(u.get("candidatesTokenCount")) + r.usage.reasoning;
                r.usage.total = u
                    .get("totalTokenCount")
                    .and_then(J::as_f64)
                    .unwrap_or(r.usage.input + r.usage.output);
                r.usage.cache_read = n(u.get("cachedContentTokenCount"));
            }
        }
        Wire::Ollama => {
            let msg = v
                .get("message")
                .ok_or_else(|| bad("key not found: message"))?;
            r.text = msg.get("content").and_then(J::as_str).unwrap_or("").into();
            r.thinking = msg.get("thinking").and_then(J::as_str).unwrap_or("").into();
            r.usage.input = n(v.get("prompt_eval_count"));
            r.usage.output = n(v.get("eval_count"));
            r.usage.total = r.usage.input + r.usage.output;
        }
        Wire::Decisions => {
            let answer = v
                .get("answers")
                .and_then(|a| a.get("decision"))
                .ok_or_else(|| bad("key not found: answers"))?;
            r.answers = Some(answer.clone());
            if let Some(u) = v.get("usage") {
                r.usage.input = n(u.get("input_tokens"));
                r.usage.output = n(u.get("output_tokens"));
                r.usage.total = r.usage.input + r.usage.output;
            }
            // TypeSafe's prices, which the extension applies: $0.03 a million input tokens
            // and $0.09 a million output tokens (NetLogo 7.0.4 with the extension).
            r.usage.cost = Some(r.usage.input * 0.03e-6 + r.usage.output * 0.09e-6);
        }
    }
    Ok(r)
}
