//! Keeping secrets out of recordings: authentication headers are dropped, keys in
//! a query string are removed, and any value of a secret Logos passed to the run is replaced
//! wherever it appears in what is stored.

/// Request headers that carry authentication, or that belong to the connection rather than the
/// call. They are never stored, and the hop-by-hop ones are not forwarded either.
const DROPPED: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "x-api-key",
    "x-goog-api-key",
    "api-key",
    "cookie",
    "set-cookie",
    "openai-organization",
    "openai-project",
    "host",
    "content-length",
    "connection",
    "keep-alive",
    "proxy-connection",
    "transfer-encoding",
    "te",
    "upgrade",
    "accept-encoding",
];

/// Query parameters that carry keys (Gemini accepts `?key=`).
const QUERY_KEYS: &[&str] = &["key", "api_key", "apikey", "access_token"];

/// Whether a request header is stored with the call.
pub fn keep_header(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    !DROPPED.contains(&n.as_str()) && n != crate::TAG_HEADER
}

/// A path with keys removed from its query string.
pub fn path(path: &str) -> String {
    let Some((p, q)) = path.split_once('?') else {
        return path.to_owned();
    };
    let kept: Vec<&str> = q
        .split('&')
        .filter(|kv| {
            let k = kv.split('=').next().unwrap_or("");
            !QUERY_KEYS.contains(&k.to_ascii_lowercase().as_str())
        })
        .collect();
    if kept.is_empty() {
        p.to_owned()
    } else {
        format!("{p}?{}", kept.join("&"))
    }
}

/// Secret values to replace, with their names.
#[derive(Clone, Default)]
pub struct Secrets(Vec<(String, String)>);

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = self.0.iter().map(|(n, _)| n.as_str()).collect();
        write!(f, "Secrets({names:?})")
    }
}

impl Secrets {
    /// From `(name, value)` pairs; values shorter than 8 characters are ignored, since replacing
    /// them would mangle ordinary text.
    pub fn new(pairs: impl IntoIterator<Item = (String, String)>) -> Secrets {
        let mut v: Vec<(String, String)> = pairs
            .into_iter()
            .filter(|(_, value)| value.len() >= 8)
            .collect();
        // Longest first, so a value containing another is replaced whole.
        v.sort_by_key(|(_, value)| std::cmp::Reverse(value.len()));
        Secrets(v)
    }

    /// `text` with every secret value replaced by `<secret NAME>`.
    pub fn scrub(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for (name, value) in &self.0 {
            if out.contains(value.as_str()) {
                out = out.replace(value.as_str(), &format!("<secret {name}>"));
            }
        }
        out
    }

    /// The same for a JSON value, string by string.
    pub fn scrub_json(&self, v: &mut serde_json::Value) {
        use serde_json::Value;
        if self.0.is_empty() {
            return;
        }
        match v {
            Value::String(s) => *s = self.scrub(s),
            Value::Array(a) => a.iter_mut().for_each(|x| self.scrub_json(x)),
            Value::Object(o) => o.values_mut().for_each(|x| self.scrub_json(x)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_keys() {
        assert!(!keep_header("Authorization"));
        assert!(!keep_header("x-api-key"));
        assert!(!keep_header(crate::TAG_HEADER));
        assert!(keep_header("anthropic-version"));
        assert_eq!(
            path("/v1beta/models/g:generateContent?key=AIza123&alt=sse"),
            "/v1beta/models/g:generateContent?alt=sse"
        );
        assert_eq!(path("/x?key=1"), "/x");
        let s = Secrets::new([
            ("ANTHROPIC_API_KEY".into(), "sk-ant-abcdefgh".into()),
            ("SHORT".into(), "abc".into()),
        ]);
        assert_eq!(
            s.scrub("key sk-ant-abcdefgh and abc"),
            "key <secret ANTHROPIC_API_KEY> and abc"
        );
        let mut j = serde_json::json!({"a": ["sk-ant-abcdefgh"]});
        s.scrub_json(&mut j);
        assert_eq!(j, serde_json::json!({"a": ["<secret ANTHROPIC_API_KEY>"]}));
        assert!(!format!("{s:?}").contains("sk-ant"));
    }
}
