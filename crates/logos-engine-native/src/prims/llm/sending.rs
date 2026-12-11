//! Sending a call: where it goes (a provider's address, a base URL or the recording proxy), which
//! keys may go with it, the host's limits and approved servers, and the retries after a 429 or a
//! server error.

use super::*;

/// Where a model's calls go and what the host gives them: the recording proxy, if any, and
/// the keys.
pub(super) struct Host<'e> {
    pub(super) env: &'e [(String, String)],
}

impl Host<'_> {
    pub(super) fn var(&self, name: &str) -> Option<&str> {
        self.env
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.trim().is_empty())
    }

    pub(super) fn proxy(&self) -> Option<&str> {
        self.var("LOGOS_LLM_PROXY")
            .map(|p| p.trim().trim_end_matches('/'))
    }

    /// The key for the provider: the host's, then the configuration's. A key the host gives
    /// goes only where its owner meant: the provider's own address, this computer, or an
    /// address the host named itself ([`Host::allows`]). A model's configuration names its
    /// own addresses, so a key from the environment is never sent to one of those.
    pub(super) fn key(&self, p: Provider, s: &Settings) -> Option<String> {
        let host = p
            .key_variables()
            .iter()
            .find_map(|v| self.var(v))
            .filter(|k| self.allows(k, p, s))
            .map(str::to_owned);
        host.or_else(|| s.key(p))
    }

    /// Why the host's key for the provider is not used, when there is one and it isn't.
    pub(super) fn withheld(&self, p: Provider, s: &Settings) -> Option<String> {
        let key = p.key_variables().iter().find_map(|v| self.var(v))?;
        if self.allows(key, p, s) {
            return None;
        }
        Some(format!(
            "The key from {} is not sent to {}, which is not {}'s own address: the model's configuration chose it. Put the key in the configuration (`{}_api_key`), or name the address in the host's settings (`LOGOS_LLM_KEY_ORIGINS`).",
            p.key_variables()[0],
            origin_of(&s.base_url(p)),
            p.title(),
            p.name()
        ))
    }

    /// Whether `key`, which the host gave, may go to the provider's address in `s`. A
    /// placeholder (`logos-key:NAME`) always may: the recording proxy checks where it goes.
    pub(super) fn allows(&self, key: &str, p: Provider, s: &Settings) -> bool {
        if key.starts_with("logos-key:") {
            return true;
        }
        let to = origin_of(&s.base_url(p));
        if to == origin_of(p.default_base_url()) || is_loopback(&to) {
            return true;
        }
        // Addresses the host chose: the base URLs it set for the providers' libraries, and a
        // list of origins.
        const NAMED: &[&str] = &[
            "ANTHROPIC_BASE_URL",
            "OPENAI_BASE_URL",
            "GOOGLE_GEMINI_BASE_URL",
            "TYPESAFE_BASE_URL",
        ];
        NAMED
            .iter()
            .filter_map(|n| self.var(n))
            .chain(
                self.var("LOGOS_LLM_KEY_ORIGINS")
                    .into_iter()
                    .flat_map(|l| l.split(',')),
            )
            .any(|o| origin_of(o.trim()).eq_ignore_ascii_case(&to) && !o.trim().is_empty())
    }

    /// The address a call to `url` is sent to: through the proxy's `/forward/` route when
    /// there is a proxy.
    pub(super) fn address(&self, url: &str) -> String {
        match self.proxy() {
            Some(proxy) => match url.split_once("://") {
                Some((scheme, rest)) => format!("{proxy}/forward/{scheme}/{rest}"),
                None => url.to_owned(),
            },
            None => url.to_owned(),
        }
    }
}

/// An address's scheme and host (and port), in lower case: where a key may go.
pub(super) fn origin_of(url: &str) -> String {
    let url = url.trim().to_ascii_lowercase();
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let rest = rest.split(['/', '?', '#']).next().unwrap_or("");
            // Anything before an `@` is a login, not the host.
            let host = rest.rsplit_once('@').map_or(rest, |(_, h)| h);
            format!("{scheme}://{host}")
        }
        None => url,
    }
}

/// Whether an origin is this computer.
pub(super) fn is_loopback(origin: &str) -> bool {
    let host = origin.split_once("://").map_or(origin, |(_, h)| h);
    let host = if host.starts_with('[') {
        host.split(']').next().map_or(host, |h| &h[1..])
    } else {
        host.rsplit_once(':').map_or(host, |(h, _)| h)
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

/// A server as the user approves it: host and port in lower case, the port of the scheme when
/// the address has none.
pub(super) fn server_of(url: &str) -> String {
    let origin = origin_of(url);
    let (scheme, host) = origin.split_once("://").unwrap_or(("https", &origin));
    let has_port = if host.starts_with('[') {
        host.contains("]:")
    } else {
        host.contains(':')
    };
    if has_port {
        host.to_owned()
    } else {
        format!("{host}:{}", if scheme == "http" { 80 } else { 443 })
    }
}

/// Whether the host's list of approved servers (`LOGOS_LLM_ALLOW_HOSTS`, comma separated
/// `host` or `host:port`) names `server`. A name without a port is the web's own ports.
pub(super) fn listed(list: &str, server: &str) -> bool {
    let (host, port) = server.rsplit_once(':').unwrap_or((server, ""));
    list.split(',')
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| !e.is_empty())
        .any(|e| e == server || (e == host && (port == "443" || port == "80")))
}

/// A limit the host gave, as a positive whole number; anything else is no limit.
pub(super) fn limit(host: &Host, name: &str) -> Option<u64> {
    host.var(name)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|n| *n > 0)
}

pub(super) fn reason_phrase(status: u16) -> &'static str {
    match status {
        400 => "bad request",
        401 => "unauthorized",
        403 => "forbidden",
        404 => "not found",
        408 => "request timeout",
        409 => "conflict",
        413 => "request too large",
        422 => "unprocessable request",
        429 => "rate limited",
        500 => "server error",
        502 => "bad gateway",
        503 => "service unavailable",
        504 => "gateway timeout",
        _ if status >= 500 => "server error",
        _ => "error",
    }
}

/// Sends a request, trying again after a 429 or a server error, as the extension does: five
/// more times by default (`retry_max_retries`), waiting 1, 2, 4, 8 and 16 seconds, never more
/// in all than `retry_max_elapsed_seconds`. The extension adds a random part to its waits; the
/// waits here have none, so they draw no random numbers. Returns the reply's body and the time
/// taken.
pub(super) fn send(
    host: &Host,
    s: &Settings,
    p: Provider,
    req: &Request,
    tag: &str,
    halt: Option<&std::sync::atomic::AtomicBool>,
) -> std::result::Result<(String, f64), String> {
    let timeout = s
        .number("timeout_seconds")
        .filter(|t| *t > 0.0)
        .unwrap_or(30.0);
    let retries = s
        .number("retry_max_retries")
        .filter(|r| *r >= 0.0)
        .unwrap_or(5.0) as u32;
    let max_elapsed = s
        .number("retry_max_elapsed_seconds")
        .filter(|r| *r > 0.0)
        .unwrap_or(120.0);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs_f64(timeout)))
        .proxy(None)
        .build()
        .into();
    let address = host.address(&req.url);
    let body = req.body.to_string();
    let t0 = Instant::now();
    let mut attempt = 0;
    loop {
        attempt += 1;
        let mut call = agent
            .post(&address)
            .header("Content-Type", "application/json");
        for (k, v) in &req.headers {
            call = call.header(k, v);
        }
        if host.proxy().is_some() {
            call = call.header("X-Logos-Tag", tag);
        }
        let mut response = call
            .send(body.as_bytes())
            .map_err(|e| format!("{} request failed: {e}", p.title()))?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .with_config()
            .limit(64 << 20)
            .read_to_string()
            .map_err(|e| format!("{} request failed: {e}", p.title()))?;
        if status < 300 {
            return Ok((text, t0.elapsed().as_secs_f64() * 1000.0));
        }
        let retryable = status == 429 || status >= 500;
        let wait = Duration::from_secs(1 << (attempt - 1).min(6));
        let in_time = t0.elapsed() + wait <= Duration::from_secs_f64(max_elapsed);
        if !retryable {
            return Err(format!(
                "{} rejected the request: HTTP {status} ({}). Check the model name and request settings in your config. Details: {text}",
                p.title(),
                reason_phrase(status)
            ));
        }
        if attempt > retries || !in_time {
            return Err(format!(
                "{} returned HTTP {status} ({}) after {attempt} attempts. Try again shortly, or lower concurrency with the throttling settings. Details: {text}",
                p.title(),
                reason_phrase(status)
            ));
        }
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if halt.is_some_and(|h| h.load(std::sync::atomic::Ordering::Relaxed)) {
                return Err("halted".into());
            }
            std::thread::sleep(Duration::from_millis(50).min(until - Instant::now()));
        }
    }
}

/// Whether an Ollama server answers at its address within a second. Through a recording
/// proxy it is taken as reachable: the proxy forwards calls that aren't language model calls
/// unrecorded, even in replay, and a replay must not depend on the network.
pub(super) fn ollama_reachable(host: &Host, s: &Settings) -> bool {
    if host.proxy().is_some() {
        return true;
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(1)))
        .proxy(None)
        .build()
        .into();
    agent
        .get(format!("{}/api/tags", s.base_url(Provider::Ollama)))
        .call()
        .is_ok()
}

/// Why a configuration's provider can't be used, if it can't: a missing key, or an Ollama
/// that doesn't answer. `loaded` gives `llm:load-config`'s wording.
pub(super) fn not_ready(host: &Host, s: &Settings, p: Provider, loaded: bool) -> Option<String> {
    let help = format!("For help: print llm:provider-help \"{}\"", p.name());
    let prefix = if loaded { "Config loaded but " } else { "" };
    if p.needs_key() {
        if host.key(p, s).is_none() {
            if let Some(why) = host.withheld(p, s) {
                return Some(format!("{prefix}{why}"));
            }
            let call = if loaded {
                ""
            } else {
                " or call llm:set-api-key"
            };
            return Some(format!(
                "{prefix}{} provider requires an API key. Set '{}_api_key' in config{call}. {help}",
                p.title(),
                p.name()
            ));
        }
    } else if !ollama_reachable(host, s) {
        return Some(format!(
            "{prefix}Ollama not reachable at {}. Please start the server or change ollama_base_url in config. {help}",
            s.base_url(p)
        ));
    }
    None
}
