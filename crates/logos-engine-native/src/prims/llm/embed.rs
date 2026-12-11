//! Embeddings for the `llm:` primitives: Logos's addition to NetLogo's LLM extension, which has
//! no embedding primitive (`docs/llm-embeddings.md`).
//!
//! - **The call.** One request per text, in the provider's own format: OpenAI's `/embeddings`
//!   (OpenRouter and Together AI too), Gemini's `:embedContent` and Ollama's `/api/embed`.
//!   It goes through [`Machine::llm_send`](super::Machine), so it is checked against the
//!   protected datasets, needs the user's approval of the server, counts toward
//!   the user's limits, carries the agent's tag, and goes through the recording proxy,
//!   which records and replays it like a chat call.
//! - **The similarity helpers.** [`dot`], [`cosine`] and [`nearest`] are fixed procedures on
//!   64-bit numbers, so the same vectors give the same bits on every platform and run: the
//!   sums run from the first place to the last, there is no fused multiply-add, the only
//!   function is the square root (which IEEE 754 rounds exactly), and ties are broken by the
//!   candidate's place, never by a hash or a sort that is not stable. The Python module
//!   (`logos_llm.py`) does the same sums in the same order.

use serde_json::Value as J;

use super::{Provider, Reply, Request, Settings, Usage, Wire, jobj, jstr, parse};

/// The embedding model a provider uses when the configuration names none.
pub(super) fn default_model(p: Provider) -> &'static str {
    match p {
        Provider::Openai => "text-embedding-3-small",
        Provider::Openrouter => "openai/text-embedding-3-small",
        Provider::Together => "BAAI/bge-base-en-v1.5",
        Provider::Gemini => "gemini-embedding-001",
        Provider::Ollama => "nomic-embed-text",
        Provider::Groq | Provider::Anthropic | Provider::Typesafe => "",
    }
}

/// Why a provider can't embed, or `None` when it can.
pub(super) fn unsupported(p: Provider) -> Option<String> {
    match p {
        Provider::Anthropic => Some(
            "Anthropic has no embeddings API; use llm:set-provider with openai, gemini, ollama, openrouter or together"
                .to_owned(),
        ),
        Provider::Groq => Some(
            "Groq has no embeddings API; use llm:set-provider with openai, gemini, ollama, openrouter or together"
                .to_owned(),
        ),
        Provider::Typesafe => Some(
            "typesafe (Jev) returns decisions, not embeddings; use llm:set-provider with openai, gemini, ollama, openrouter or together"
                .to_owned(),
        ),
        _ => None,
    }
}

pub(super) fn model(s: &Settings, p: Provider) -> String {
    s.get("embedding_model")
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map_or_else(|| default_model(p).to_owned(), str::to_owned)
}

/// Whether a request's address is an embedding call.
pub(super) fn is_embedding_url(url: &str) -> bool {
    let path = url.split('?').next().unwrap_or(url);
    path.ends_with("/embeddings") || path.ends_with("/api/embed") || path.contains(":embedContent")
}

/// The request for one text in the provider's format.
pub(super) fn request(s: &Settings, p: Provider, key: Option<&str>, text: &str) -> Request {
    let model = model(s, p);
    let base = s.base_url(p);
    match p.wire() {
        Wire::Gemini => {
            let url = match key {
                Some(k) => format!("{base}/models/{model}:embedContent?key={k}"),
                None => format!("{base}/models/{model}:embedContent"),
            };
            Request {
                url,
                headers: Vec::new(),
                body: jobj([
                    ("model", jstr(&format!("models/{model}"))),
                    (
                        "content",
                        jobj([("parts", J::Array(vec![jobj([("text", jstr(text))])]))]),
                    ),
                ]),
            }
        }
        Wire::Ollama => Request {
            url: format!("{base}/api/embed"),
            headers: Vec::new(),
            body: jobj([("model", jstr(&model)), ("input", jstr(text))]),
        },
        _ => Request {
            url: format!("{base}/embeddings"),
            headers: key
                .map(|k| vec![("Authorization".to_owned(), format!("Bearer {k}"))])
                .unwrap_or_default(),
            body: jobj([
                ("model", jstr(&model)),
                ("input", jstr(text)),
                ("encoding_format", jstr("float")),
            ]),
        },
    }
}

/// The vector and the usage in a provider's reply.
pub(super) fn read(p: Provider, body: &str) -> Result<Reply, String> {
    let bad = |why: &str| {
        format!(
            "Failed to parse {} embedding response: {why}\nResponse: {body}",
            p.name()
        )
    };
    let v = parse(body).map_err(|e| bad(&e))?;
    let n = |v: Option<&J>| v.and_then(J::as_f64).unwrap_or(0.0);
    let mut usage = Usage {
        calls: 1.0,
        ..Usage::default()
    };
    let numbers = match p.wire() {
        Wire::Gemini => v.pointer("/embedding/values"),
        Wire::Ollama => {
            usage.input = n(v.get("prompt_eval_count"));
            usage.total = usage.input;
            v.pointer("/embeddings/0")
        }
        _ => {
            if let Some(u) = v.get("usage") {
                usage.input = n(u.get("prompt_tokens"));
                usage.total = u
                    .get("total_tokens")
                    .and_then(J::as_f64)
                    .unwrap_or(usage.input);
                usage.cost = u.get("cost").and_then(J::as_f64);
            }
            v.pointer("/data/0/embedding")
        }
    }
    .and_then(J::as_array)
    .ok_or_else(|| bad("key not found: the embedding"))?;
    let mut vector = Vec::with_capacity(numbers.len());
    for x in numbers {
        match x.as_f64() {
            Some(f) if f.is_finite() => vector.push(f),
            _ => return Err(bad("the embedding holds something that is not a number")),
        }
    }
    if vector.is_empty() {
        return Err(bad("the embedding is empty"));
    }
    Ok(Reply {
        usage,
        vector,
        ..Reply::default()
    })
}

// --- Similarity -------------------------------------------------------------------------------

/// The sum of the products of the places, from the first to the last.
pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    let mut sum = 0.0_f64;
    for (x, y) in a.iter().zip(b) {
        // A product, then a sum: two roundings, never one fused.
        let product = *x * *y;
        sum += product;
    }
    sum
}

/// The cosine of the angle between two vectors: `dot(a, b) / (sqrt(dot(a, a)) * sqrt(dot(b, b)))`,
/// held to [-1, 1] (rounding can pass them by one step).
pub(crate) fn cosine(a: &[f64], b: &[f64]) -> Result<f64, String> {
    if a.len() != b.len() {
        return Err(format!(
            "llm:cosine: the vectors have different lengths: {} and {}",
            a.len(),
            b.len()
        ));
    }
    if a.is_empty() {
        return Err("llm:cosine: the vectors are empty".into());
    }
    let (na, nb) = (dot(a, a).sqrt(), dot(b, b).sqrt());
    if na == 0.0 || nb == 0.0 {
        return Err("llm:cosine: a vector of zeros has no direction".into());
    }
    Ok((dot(a, b) / (na * nb)).clamp(-1.0, 1.0))
}

/// The `k` candidates nearest to the query by cosine, as `(place, cosine)`, best first. The
/// place is 0-based. Equal cosines keep the candidates' order.
pub(crate) fn nearest(
    query: &[f64],
    candidates: &[Vec<f64>],
    k: usize,
) -> Result<Vec<(usize, f64)>, String> {
    let mut scored = Vec::with_capacity(candidates.len());
    for (i, c) in candidates.iter().enumerate() {
        let score = cosine(query, c).map_err(|e| format!("{e} (candidate {i})"))?;
        scored.push((i, score));
    }
    // Scores are never NaN, so the comparison is total (and +0 equals -0); the place breaks ties.
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    scored.truncate(k);
    Ok(scored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_adds_from_the_first_place() {
        // Not associative: 1e16 + 1 + 1 differs by order, so the order is part of the result.
        let a = [1e16, 1.0, 1.0];
        let b = [1.0, 1.0, 1.0];
        assert_eq!(dot(&a, &b), 1e16);
    }

    #[test]
    fn cosine_of_known_vectors() {
        assert_eq!(cosine(&[1.0, 0.0], &[1.0, 0.0]).unwrap(), 1.0);
        assert_eq!(cosine(&[1.0, 0.0], &[0.0, 1.0]).unwrap(), 0.0);
        assert_eq!(cosine(&[1.0, 0.0], &[-2.0, 0.0]).unwrap(), -1.0);
        assert!(cosine(&[1.0], &[1.0, 2.0]).is_err());
        assert!(cosine(&[0.0, 0.0], &[1.0, 2.0]).is_err());
    }

    #[test]
    fn nearest_keeps_the_candidates_order_for_equal_scores() {
        let c = vec![
            vec![0.0, 1.0],
            vec![1.0, 0.0],
            vec![2.0, 0.0],
            vec![1.0, 1.0],
        ];
        let n = nearest(&[1.0, 0.0], &c, 3).unwrap();
        let places: Vec<usize> = n.iter().map(|x| x.0).collect();
        assert_eq!(places, vec![1, 2, 3]);
        assert_eq!(nearest(&[1.0, 0.0], &c, 99).unwrap().len(), 4);
    }

    #[test]
    fn replies_read_in_each_format() {
        let r = read(
            Provider::Openai,
            r#"{"data":[{"embedding":[0.5,-0.25]}],"usage":{"prompt_tokens":3,"total_tokens":3}}"#,
        )
        .unwrap();
        assert_eq!(r.vector, vec![0.5, -0.25]);
        assert_eq!(r.usage.total, 3.0);
        let r = read(
            Provider::Ollama,
            r#"{"embeddings":[[1.0,2.0]],"prompt_eval_count":4}"#,
        )
        .unwrap();
        assert_eq!(r.vector, vec![1.0, 2.0]);
        assert_eq!(r.usage.input, 4.0);
        let r = read(Provider::Gemini, r#"{"embedding":{"values":[0.125]}}"#).unwrap();
        assert_eq!(r.vector, vec![0.125]);
        assert!(read(Provider::Openai, r#"{"data":[{"embedding":[]}]}"#).is_err());
    }
}
