//! The providers the extension knows: their names, wire formats, default addresses, models
//! and token limits, the keys they need, and the setup help `llm:provider-help` shows.

/// The providers the extension knows, in `llm:providers-all`'s order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Provider {
    Anthropic,
    Gemini,
    Groq,
    Ollama,
    Openai,
    Openrouter,
    Together,
    Typesafe,
}

/// The providers in the order two of the extension's messages list them (`llm:set-provider`'s
/// and `llm:provider-help`'s for a name it doesn't know, NetLogo 7.0.4).
pub(super) const LISTED: &str =
    "groq, openrouter, ollama, typesafe, gemini, together, anthropic, openai";

pub(super) const PROVIDERS: [Provider; 8] = [
    Provider::Anthropic,
    Provider::Gemini,
    Provider::Groq,
    Provider::Ollama,
    Provider::Openai,
    Provider::Openrouter,
    Provider::Together,
    Provider::Typesafe,
];

/// How a provider's requests and replies are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Wire {
    /// OpenAI's chat completions, which OpenRouter, Together AI and Groq take too.
    Openai,
    Anthropic,
    Gemini,
    Ollama,
    /// TypeSafe's decisions (`/v1/systemone`).
    Decisions,
}

impl Provider {
    pub(super) fn from_name(name: &str) -> Option<Provider> {
        PROVIDERS
            .into_iter()
            .find(|p| p.name().eq_ignore_ascii_case(name.trim()))
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic",
            Provider::Gemini => "gemini",
            Provider::Groq => "groq",
            Provider::Ollama => "ollama",
            Provider::Openai => "openai",
            Provider::Openrouter => "openrouter",
            Provider::Together => "together",
            Provider::Typesafe => "typesafe",
        }
    }

    /// The name the extension's messages give it.
    pub(super) fn title(self) -> &'static str {
        match self {
            Provider::Anthropic => "Anthropic (Claude)",
            Provider::Gemini => "Google Gemini",
            Provider::Groq => "Groq",
            Provider::Ollama => "Ollama",
            Provider::Openai => "OpenAI",
            Provider::Openrouter => "OpenRouter",
            Provider::Together => "Together AI",
            Provider::Typesafe => "TypeSafe (Jev)",
        }
    }

    pub(super) fn wire(self) -> Wire {
        match self {
            Provider::Anthropic => Wire::Anthropic,
            Provider::Gemini => Wire::Gemini,
            Provider::Ollama => Wire::Ollama,
            Provider::Typesafe => Wire::Decisions,
            Provider::Groq | Provider::Openai | Provider::Openrouter | Provider::Together => {
                Wire::Openai
            }
        }
    }

    pub(super) fn default_base_url(self) -> &'static str {
        match self {
            Provider::Anthropic => "https://api.anthropic.com/v1",
            Provider::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Provider::Groq => "https://api.groq.com/openai/v1",
            Provider::Ollama => "http://localhost:11434",
            Provider::Openai => "https://api.openai.com/v1",
            Provider::Openrouter => "https://openrouter.ai/api/v1",
            Provider::Together => "https://api.together.xyz/v1",
            Provider::Typesafe => "https://api.typesafe.ai",
        }
    }

    /// The token limit a request carries when the configuration names none (NetLogo 7.0.4 with
    /// the extension: 4000 for Anthropic, 2048 for Gemini and Ollama, 1000 for the others).
    pub(super) fn default_max_tokens(self) -> f64 {
        match self {
            Provider::Anthropic => 4000.0,
            Provider::Gemini | Provider::Ollama => 2048.0,
            _ => 1000.0,
        }
    }

    /// The variables a host gives a key in: Logos's credential store names, as the LLM
    /// bridge's (`logos_llm::bridge::default_key_name`) and the providers' own libraries do.
    pub(super) fn key_variables(self) -> &'static [&'static str] {
        match self {
            Provider::Anthropic => &["ANTHROPIC_API_KEY"],
            Provider::Gemini => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            Provider::Groq => &["GROQ_API_KEY"],
            Provider::Ollama => &[],
            Provider::Openai => &["OPENAI_API_KEY"],
            Provider::Openrouter => &["OPENROUTER_API_KEY"],
            Provider::Together => &["TOGETHER_API_KEY"],
            Provider::Typesafe => &["JEV_API_KEY", "TYPESAFE_API_KEY"],
        }
    }

    pub(super) fn needs_key(self) -> bool {
        self != Provider::Ollama
    }

    /// The extension's setup instructions for the provider (`llm:provider-help`), as NetLogo
    /// 7.0.4 shows them.
    pub(super) fn help(self) -> &'static str {
        match self {
            Provider::Anthropic => HELP_ANTHROPIC,
            Provider::Gemini => HELP_GEMINI,
            Provider::Groq => HELP_GROQ,
            Provider::Ollama => HELP_OLLAMA,
            Provider::Openai => HELP_OPENAI,
            Provider::Openrouter => HELP_OPENROUTER,
            Provider::Together => HELP_TOGETHER,
            Provider::Typesafe => HELP_TYPESAFE,
        }
    }
}

// The setup instructions `llm:provider-help` reports, as NetLogo 7.0.4 with the extension
// shows them.
pub(super) const HELP_ANTHROPIC: &str = "Anthropic (Claude) Setup Instructions:\n\n1. Get an API key:\n   - Visit https://console.anthropic.com/\n   - Create a new API key\n\n2. Set the key:\n   - In config file: anthropic_api_key=sk-ant-your-key-here\n   - Or at runtime: llm:set-api-key \"sk-ant-your-key-here\"\n\n3. Verify:\n   - Check llm:provider-status for \"has-key: true\"";

pub(super) const HELP_GEMINI: &str = "Google Gemini Setup Instructions:\n\n1. Get an API key:\n   - Visit https://makersuite.google.com/app/apikey\n   - Create a new API key\n\n2. Set the key:\n   - In config file: gemini_api_key=your-key-here\n   - Or at runtime: llm:set-api-key \"your-key-here\"\n\n3. Verify:\n   - Check llm:provider-status for \"has-key: true\"";

pub(super) const HELP_GROQ: &str = "Groq Setup Instructions:\n\n1. Get an API key:\n   - Visit https://console.groq.com/keys\n   - Create a new API key\n\n2. Set the key:\n   - In config file: groq_api_key=gsk_your-key-here\n   - Or at runtime: llm:set-api-key \"gsk_your-key-here\"\n\n3. Set a model:\n   - llm:set-model \"openai/gpt-oss-20b\"\n   - llm:set-model \"openai/gpt-oss-120b\"\n   - llm:set-model \"qwen/qwen3.8-27b\"\n\n4. Verify:\n   - Check llm:provider-status for \"has-key: true\"\n\nGroq's free tier is fast and generous — a good fit for classrooms.\nBrowse models: https://console.groq.com/docs/models";

pub(super) const HELP_OLLAMA: &str = "Ollama Setup Instructions:\n\n1. Install Ollama:\n   - Visit https://ollama.ai/download\n   - Download and install for your platform\n\n2. Start Ollama server:\n   - Open terminal and run: ollama serve\n   - Or start Ollama app (it runs in background)\n\n3. Pull a model:\n   - Run: ollama pull llama3.2\n   - Or try: ollama pull deepseek-r1:1.5b (smaller)\n\n4. Verify installation:\n   - Check llm:provider-status for \"reachable: true\"\n\n5. Custom server URL:\n   - In config: ollama_base_url=http://your-server:11434\n   - Default: http://localhost:11434\n\nFor more models: ollama.ai/library";

pub(super) const HELP_OPENAI: &str = "OpenAI Setup Instructions:\n\n1. Get an API key:\n   - Visit https://platform.openai.com/api-keys\n   - Create a new API key\n\n2. Set the key:\n   - In config file: openai_api_key=sk-your-key-here\n   - Or at runtime: llm:set-api-key \"sk-your-key-here\"\n\n3. Verify:\n   - Check llm:provider-status for \"has-key: true\"";

pub(super) const HELP_OPENROUTER: &str = "OpenRouter Setup Instructions:\n\n1. Get an API key:\n   - Visit https://openrouter.ai/keys\n   - Create a new API key\n\n2. Set the key:\n   - In config file: openrouter_api_key=sk-or-your-key-here\n   - Or at runtime: llm:set-api-key \"sk-or-your-key-here\"\n\n3. Set a model (vendor-prefixed):\n   - llm:set-model \"openai/gpt-oss-20b\"\n   - llm:set-model \"anthropic/claude-haiku-5.5\"\n   - llm:set-model \"google/gemini-3.5-flash-lite\"\n\n4. Verify:\n   - Check llm:provider-status for \"has-key: true\"\n\nBrowse 200+ models: https://openrouter.ai/models";

pub(super) const HELP_TOGETHER: &str = "Together AI Setup Instructions:\n\n1. Get an API key:\n   - Visit https://api.together.ai/settings/api-keys\n   - Create a new API key\n\n2. Set the key:\n   - In config file: together_api_key=your-key-here\n   - Or at runtime: llm:set-api-key \"your-key-here\"\n\n3. Set a model (vendor-prefixed):\n   - llm:set-model \"Qwen/Qwen3.8-Flash\"\n   - llm:set-model \"openai/gpt-oss-120b\"\n   - llm:set-model \"deepseek-ai/DeepSeek-V4.1-Flash\"\n\n4. Verify:\n   - Check llm:provider-status for \"has-key: true\"\n\nBrowse models: https://api.together.ai/models";

pub(super) const HELP_TYPESAFE: &str = "TypeSafe (Jev) Setup Instructions:\n\nJev answers typed questions with calibrated probabilities instead of\nwriting text. Use llm:decide, llm:decide-all or llm:choose with it;\nllm:chat and the other text primitives are not available.\n\n1. Get an API key:\n   - Visit https://console.typesafe.ai/\n   - Create a new API key\n\n2. Set the key:\n   - In config file: typesafe_api_key=your-key-here\n   - Or at runtime: llm:set-api-key \"your-key-here\"\n\n3. Set a model (optional):\n   - llm:set-model \"jev-latest\"   (stable, the default)\n   - llm:set-model \"jev-preview\"  (newest release)\n   - llm:set-model \"jev-1.14.0\"   (pinned version)\n\n4. Verify:\n   - Check llm:provider-status for \"has-key: true\"\n\nDocs: https://docs.typesafe.ai";

/// The extension's model catalog as `llm:list-models` shows it in 1.1.0: each provider's
/// models, in order, a `*` before the default and a `+` after a model it marks `[reasoning]`.
pub(super) const CATALOG: &str = "[anthropic]\nclaude-fable-5\nclaude-fable-5-1\nclaude-haiku-4-5-20251001\n*claude-haiku-5-5\nclaude-opus-4-5-20251101\nclaude-opus-4-6\nclaude-opus-4-7\nclaude-opus-4-8\nclaude-opus-5\nclaude-opus-5-5\nclaude-sonnet-4-6\nclaude-sonnet-5\nclaude-sonnet-5-5\n[gemini]\ngemini-2.5-flash+\ngemini-2.5-flash-lite+\ngemini-2.5-pro+\ngemini-3-flash-preview\ngemini-3.1-pro-preview+\n*gemini-3.5-flash-lite+\ngemini-3.6-flash+\ngemini-3.8-flash+\ngemini-4-argon\n[groq]\nmeta-models/muse-spark-open\nminimaxai/minimax-m2.7\nopenai/gpt-oss-120b+\n*openai/gpt-oss-20b+\nqwen/qwen3.8-27b+\n[ollama]\ncodellama:13b\ncodellama:34b\ncodellama:7b\ndeepseek-coder-v2:16b\ndeepseek-coder-v2:6.7b\ndeepseek-r1:1.5b+\ndeepseek-r1:14b+\ndeepseek-r1:32b+\ndeepseek-r1:70b+\ndeepseek-r1:8b+\ngemma2:27b\ngemma2:2b\ngemma2:9b\ngemma3:12b\ngemma3:4b\ngemma4:e4b\ngpt-oss:20b\nllama3.1:405b\nllama3.1:70b\nllama3.1:8b\n*llama3.2\nllama3.2:1b\nllama3.2:3b\nllama3.3:70b\nllama3.3:8b\nllava:13b\nllava:34b\nllava:7b\nmistral\nmistral-nemo:12b\nmistral:7b\nmixtral:8x22b\nmixtral:8x7b\norca-mini:3b\nphi3:14b\nphi3:3.8b\nphi4\nphi4:14b\nqwen2-vl:2b\nqwen2-vl:7b\nqwen2.5-coder:1.5b\nqwen2.5-coder:32b\nqwen2.5-coder:7b\nqwen2.5:0.5b\nqwen2.5:1.5b\nqwen2.5:14b\nqwen2.5:32b\nqwen2.5:3b\nqwen2.5:72b\nqwen2.5:7b\nqwen3.5:4b+\nqwen3.5:9b+\nqwen3:4b+\nqwen3:8b+\nsolar:10.7b\nstablelm2:1.6b\ntinyllama:1.1b\nvicuna:13b\nvicuna:7b\n[openai]\ngpt-4o-mini\ngpt-5.4+\ngpt-5.4-mini+\ngpt-5.5+\ngpt-5.6-luna+\ngpt-5.6-sol+\ngpt-5.6-terra+\ngpt-6-astra+\n*gpt-6-luna+\ngpt-6-sol+\ngpt-6.1-sol+\n[openrouter]\nanthropic/claude-haiku-5.5\ndeepseek/deepseek-v4.1-flash\ngoogle/gemini-2.5-flash\ngoogle/gemini-2.5-pro\ngoogle/gemini-3.5-flash-lite\ngoogle/gemini-3.8-flash\nmeta-llama/llama-3.1-8b-instruct\nmeta-llama/llama-3.3-70b-instruct\nmistralai/mistral-small-2603\nopenai/gpt-4o-mini\nopenai/gpt-6-luna+\nopenai/gpt-oss-120b\n*openai/gpt-oss-20b\nopenrouter/auto\nqwen/qwen3.8-27b\nqwen/qwen3.8-flash\n[together]\nMiniMaxAI/MiniMax-M3\nQwen/Qwen3.5-9B+\nQwen/Qwen3.7-Plus+\n*Qwen/Qwen3.8-Flash+\ndeepseek-ai/DeepSeek-V4.1-Flash\nmeta-models/Muse-Glimmer-30B\nmoonshotai/Kimi-K3\nnvidia/NVIDIA-Nemotron-3.5-Super-VL\nopenai/gpt-oss-120b\nzai-org/GLM-5.3-Flash\n[typesafe]\njev-1.13.0\njev-1.14.0\n*jev-latest\njev-preview";

/// A provider's models from the catalog: each one's name and whether it reasons.
pub(super) fn catalog(p: Provider) -> Vec<(&'static str, bool)> {
    let mut section = false;
    let mut out = Vec::new();
    for line in CATALOG.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix("[").and_then(|l| l.strip_suffix("]")) {
            section = name == p.name();
            continue;
        }
        if section {
            let name = line.trim_start_matches('*');
            let reasoning = name.ends_with('+');
            out.push((name.trim_end_matches('+'), reasoning));
        }
    }
    out
}

pub(super) fn default_model(p: Provider) -> &'static str {
    let mut section = false;
    for line in CATALOG.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("[").and_then(|l| l.strip_suffix("]")) {
            section = name == p.name();
        } else if section && let Some(m) = line.strip_prefix('*') {
            return m.trim_end_matches('+');
        }
    }
    ""
}

/// Whether OpenAI's API takes the model as a reasoning model: `max_completion_tokens` and no
/// temperature. The catalog's mark, or a name of one of OpenAI's reasoning families.
pub(super) fn openai_reasoning(model: &str) -> bool {
    if catalog(Provider::Openai)
        .iter()
        .any(|(m, r)| *r && *m == model)
    {
        return true;
    }
    let m = model.to_ascii_lowercase();
    let generation = m
        .strip_prefix("gpt-")
        .and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|d| d.parse::<u32>().ok());
    generation.is_some_and(|g| g >= 5)
        || (m.starts_with('o') && m[1..].starts_with(|c: char| c.is_ascii_digit()))
}

/// Whether Anthropic's API takes a temperature for the model. NetLogo 7.0.4 with the extension
/// sends none for `claude-haiku-5-5` (the default) and one for `claude-sonnet-4-6`: the
/// generations from 5 on, and Fable, have none.
pub(super) fn anthropic_temperature(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    if m.contains("fable") {
        return false;
    }
    let generation = m
        .split('-')
        .find_map(|part| part.parse::<u32>().ok().filter(|g| *g < 100));
    generation.is_none_or(|g| g < 5)
}
