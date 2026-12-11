//! The Logos LLM bridge for models: the files Logos adds to a project
//! (`logos-llm.nls`, `logos_llm.py`, `logos-llm.toml`), the settings the editor writes, the
//! edit that includes the bridge in the model's code, and the keys a run needs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, value};

/// The NetLogo procedures.
pub const NLS: &str = include_str!("../bridge/logos-llm.nls");
/// The Python module.
pub const MODULE: &str = include_str!("../bridge/logos_llm.py");

pub const NLS_FILE: &str = "logos-llm.nls";
pub const MODULE_FILE: &str = "logos_llm.py";
pub const SETTINGS_FILE: &str = "logos-llm.toml";

pub const FORMAT: i64 = 1;

/// A chat provider's settings, for every agent type or one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct ProviderSettings {
    /// `anthropic`, `openai` or `ollama`.
    pub kind: String,
    pub model: String,
    /// Ollama's address or an OpenAI-compatible server's; empty for the provider's own.
    pub address: String,
    /// The interface input box whose value overrides the address.
    pub address_input: String,
    /// The environment variable holding the key; empty for the kind's default name.
    pub key: String,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f64>,
}

/// How an agent type uses the bridge: its prompt, memory and response.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentType {
    pub system: String,
    /// With model reporters in brackets, such as `[food-storage]`.
    pub prompt: String,
    /// Past turns each agent keeps.
    pub memory: u32,
    /// `text`, `choice`, `number` or `json`.
    pub response: String,
    pub options: Vec<String>,
    pub range: Option<(f64, f64)>,
    /// For `json`: the reply's keys, set as the agent's variables of the same names.
    pub fields: Vec<String>,
    /// `retry`, `default` or `stop`.
    pub on_failure: String,
    pub retries: u32,
    /// The value when the reply can't be read and the rule is `default`.
    pub default: Option<String>,
    /// This agent type's own provider, when it differs from the shared one.
    pub provider: Option<ProviderSettings>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct DecisionOption {
    pub name: String,
    pub description: String,
}

/// A decision the user defines.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Decision {
    /// `choice`, `predicate` or `score`.
    pub kind: String,
    pub instructions: String,
    /// A prompt template with model reporters in brackets.
    pub situation: String,
    /// A choice's options or a score's levels, in order.
    pub options: Vec<DecisionOption>,
    pub agents: Vec<String>,
    /// `jev`, `openai-decisions`, `microsoft-decision`, or `chat` (the agent type's chat model).
    pub provider: String,
    pub model: String,
    /// The decision API's address (a Microsoft Foundry endpoint); empty for the provider's own.
    pub address: String,
    /// `top` (the most probable option) or `sample` (NetLogo picks with the model's random
    /// numbers).
    pub pick: String,
}

/// `logos-llm.toml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct BridgeSettings {
    pub provider: ProviderSettings,
    /// By agent type: a breed's name, `turtles`, `patches` or `observer`.
    pub agents: BTreeMap<String, AgentType>,
    /// Which agent types may send messages to which.
    pub messages: BTreeMap<String, Vec<String>>,
    pub decisions: BTreeMap<String, Decision>,
}

const HEADER: &str = "\
# The Logos LLM bridge's settings (logos-llm.nls, logos_llm.py), written by Logos's LLM
# bridge editor. NetLogo reads them too. Keys are never stored here: the bridge reads them
# from environment variables (ANTHROPIC_API_KEY, OPENAI_API_KEY, JEV_API_KEY,
# MICROSOFT_FOUNDRY_KEY, or the names given as `key`).
";

fn strings(v: &[String]) -> Array {
    let mut a = Array::new();
    for s in v {
        a.push(s.as_str());
    }
    a
}

fn provider_table(p: &ProviderSettings, t: &mut Table) {
    let mut put = |k: &str, v: &str| {
        if !v.is_empty() {
            t[k] = value(v);
        }
    };
    put("kind", &p.kind);
    put("model", &p.model);
    put("address", &p.address);
    put("address_input", &p.address_input);
    put("key", &p.key);
    if let Some(n) = p.max_tokens {
        t["max_tokens"] = value(n as i64);
    }
    if let Some(x) = p.temperature {
        t["temperature"] = value(x);
    }
}

impl BridgeSettings {
    /// The settings file. Only tables, strings, numbers, booleans, arrays and inline tables,
    /// which the module can read on Python versions without `tomllib`.
    pub fn to_toml(&self) -> String {
        let mut doc = DocumentMut::new();
        doc["format"] = value(FORMAT);
        let mut p = Table::new();
        provider_table(&self.provider, &mut p);
        doc["provider"] = Item::Table(p);
        let mut agents = Table::new();
        agents.set_implicit(true);
        for (name, a) in &self.agents {
            let mut t = Table::new();
            let mut put = |k: &str, v: &str| {
                if !v.is_empty() {
                    t[k] = value(v);
                }
            };
            put("system", &a.system);
            put("prompt", &a.prompt);
            put("response", &a.response);
            put("on_failure", &a.on_failure);
            if a.memory > 0 {
                t["memory"] = value(a.memory as i64);
            }
            if !a.options.is_empty() {
                t["options"] = value(strings(&a.options));
            }
            if let Some((lo, hi)) = a.range {
                let mut r = Array::new();
                r.push(lo);
                r.push(hi);
                t["range"] = value(r);
            }
            if !a.fields.is_empty() {
                t["fields"] = value(strings(&a.fields));
            }
            if a.on_failure == "retry" {
                t["retries"] = value(a.retries as i64);
            }
            if let Some(d) = &a.default {
                // A number stays a number, so `set` gets one in NetLogo.
                match d.trim().parse::<f64>() {
                    Ok(n) if a.response == "number" && n.fract() == 0.0 && n.abs() < 1e15 => {
                        t["default"] = value(n as i64)
                    }
                    Ok(n) if a.response == "number" => t["default"] = value(n),
                    _ => t["default"] = value(d.as_str()),
                }
            }
            if let Some(p) = &a.provider {
                let mut pt = Table::new();
                provider_table(p, &mut pt);
                t["provider"] = Item::Table(pt);
            }
            agents[name.as_str()] = Item::Table(t);
        }
        doc["agents"] = Item::Table(agents);
        if !self.messages.is_empty() {
            let mut m = Table::new();
            for (from, to) in &self.messages {
                m[from.as_str()] = value(strings(to));
            }
            doc["messages"] = Item::Table(m);
        }
        let mut decisions = Table::new();
        decisions.set_implicit(true);
        for (name, d) in &self.decisions {
            let mut t = Table::new();
            let mut put = |k: &str, v: &str| {
                if !v.is_empty() {
                    t[k] = value(v);
                }
            };
            put("kind", &d.kind);
            put("instructions", &d.instructions);
            put("situation", &d.situation);
            put("provider", &d.provider);
            put("model", &d.model);
            put("address", &d.address);
            put("pick", &d.pick);
            if !d.options.is_empty() {
                let mut a = Array::new();
                for o in &d.options {
                    let mut it = InlineTable::new();
                    it.insert("name", o.name.as_str().into());
                    if !o.description.is_empty() {
                        it.insert("description", o.description.as_str().into());
                    }
                    a.push(it);
                }
                t["options"] = value(a);
            }
            if !d.agents.is_empty() {
                t["agents"] = value(strings(&d.agents));
            }
            decisions[name.as_str()] = Item::Table(t);
        }
        doc["decisions"] = Item::Table(decisions);
        format!("{HEADER}{doc}")
    }

    pub fn from_toml(text: &str) -> Result<BridgeSettings, String> {
        let doc: DocumentMut = text.parse().map_err(|e| format!("{SETTINGS_FILE}: {e}"))?;
        if doc
            .get("format")
            .and_then(Item::as_integer)
            .unwrap_or(FORMAT)
            > FORMAT
        {
            return Err(format!("{SETTINGS_FILE} was written by a newer Logos"));
        }
        let s = |t: &dyn toml_edit::TableLike, k: &str| -> String {
            t.get(k).and_then(Item::as_str).unwrap_or("").to_owned()
        };
        let list = |t: &dyn toml_edit::TableLike, k: &str| -> Vec<String> {
            t.get(k)
                .and_then(Item::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        let num = |v: &toml_edit::Value| v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
        let provider = |t: &dyn toml_edit::TableLike| ProviderSettings {
            kind: s(t, "kind"),
            model: s(t, "model"),
            address: s(t, "address"),
            address_input: s(t, "address_input"),
            key: s(t, "key"),
            max_tokens: t
                .get("max_tokens")
                .and_then(Item::as_integer)
                .map(|n| n as u32),
            temperature: t.get("temperature").and_then(Item::as_value).and_then(num),
        };
        let mut out = BridgeSettings {
            provider: doc
                .get("provider")
                .and_then(Item::as_table_like)
                .map(provider)
                .unwrap_or_default(),
            ..BridgeSettings::default()
        };
        if let Some(agents) = doc.get("agents").and_then(Item::as_table_like) {
            for (name, item) in agents.iter() {
                let Some(t) = item.as_table_like() else {
                    continue;
                };
                out.agents.insert(
                    name.to_owned(),
                    AgentType {
                        system: s(t, "system"),
                        prompt: s(t, "prompt"),
                        memory: t.get("memory").and_then(Item::as_integer).unwrap_or(0) as u32,
                        response: s(t, "response"),
                        options: list(t, "options"),
                        range: t
                            .get("range")
                            .and_then(Item::as_array)
                            .and_then(|a| Some((num(a.get(0)?)?, num(a.get(1)?)?))),
                        fields: list(t, "fields"),
                        on_failure: s(t, "on_failure"),
                        retries: t.get("retries").and_then(Item::as_integer).unwrap_or(0) as u32,
                        default: t.get("default").and_then(Item::as_value).map(|v| match v {
                            toml_edit::Value::String(x) => x.value().clone(),
                            other => other.to_string().trim().to_owned(),
                        }),
                        provider: t
                            .get("provider")
                            .and_then(Item::as_table_like)
                            .map(provider),
                    },
                );
            }
        }
        if let Some(m) = doc.get("messages").and_then(Item::as_table_like) {
            for (from, _) in m.iter() {
                out.messages.insert(from.to_owned(), list(m, from));
            }
        }
        if let Some(ds) = doc.get("decisions").and_then(Item::as_table_like) {
            for (name, item) in ds.iter() {
                let Some(t) = item.as_table_like() else {
                    continue;
                };
                let options = t
                    .get("options")
                    .and_then(Item::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|v| match v {
                                toml_edit::Value::InlineTable(it) => DecisionOption {
                                    name: it
                                        .get("name")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("")
                                        .to_owned(),
                                    description: it
                                        .get("description")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("")
                                        .to_owned(),
                                },
                                other => DecisionOption {
                                    name: other.as_str().unwrap_or("").to_owned(),
                                    description: String::new(),
                                },
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                out.decisions.insert(
                    name.to_owned(),
                    Decision {
                        kind: s(t, "kind"),
                        instructions: s(t, "instructions"),
                        situation: s(t, "situation"),
                        options,
                        agents: list(t, "agents"),
                        provider: s(t, "provider"),
                        model: s(t, "model"),
                        address: s(t, "address"),
                        pick: s(t, "pick"),
                    },
                );
            }
        }
        Ok(out)
    }

    pub fn load(model_dir: &Path) -> Result<Option<BridgeSettings>, String> {
        match std::fs::read_to_string(model_dir.join(SETTINGS_FILE)) {
            Ok(t) => BridgeSettings::from_toml(&t).map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{SETTINGS_FILE}: {e}")),
        }
    }

    /// The environment variables a run needs for these settings: the keys of the providers
    /// the agent types and decisions use.
    pub fn key_names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut add = |kind: &str, key: &str| {
            let name = if key.is_empty() {
                default_key_name(kind).map(str::to_owned)
            } else {
                Some(key.to_owned())
            };
            if let Some(n) = name
                && !out.contains(&n)
            {
                out.push(n);
            }
        };
        add(&self.provider.kind, &self.provider.key);
        for a in self.agents.values() {
            if let Some(p) = &a.provider {
                add(&p.kind, &p.key);
            }
        }
        for d in self.decisions.values() {
            if d.provider != "chat" && !d.provider.is_empty() {
                add(&d.provider, "");
            }
        }
        out
    }
}

/// Default key names, as in Logos's provider settings.
pub fn default_key_name(kind: &str) -> Option<&'static str> {
    match kind {
        "anthropic" => Some("ANTHROPIC_API_KEY"),
        "openai" | "openai-decisions" => Some("OPENAI_API_KEY"),
        "jev" => Some("JEV_API_KEY"),
        "microsoft-decision" => Some("MICROSOFT_FOUNDRY_KEY"),
        _ => None,
    }
}

/// The model's code with the bridge included: `py` in `extensions` and `logos-llm.nls` in
/// `__includes`, added to the existing declarations or as new ones at the top. Unchanged when
/// both are there.
pub fn include_in_code(code: &str) -> String {
    let code = add_to_declaration(code, "extensions", "py", "py");
    add_to_declaration(&code, "__includes", "\"logos-llm.nls\"", "logos-llm.nls")
}

/// Adds `item` to a top-level `keyword [ ... ]` declaration unless `present` is already in it.
fn add_to_declaration(code: &str, keyword: &str, item: &str, present: &str) -> String {
    let lower = code.to_ascii_lowercase();
    let mut search = 0;
    while let Some(at) = lower[search..].find(keyword) {
        let start = search + at;
        search = start + keyword.len();
        // A declaration starts a line (after spaces) and isn't in a comment.
        let line_start = code[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
        if !code[line_start..start].trim().is_empty() {
            continue;
        }
        let after = &code[start + keyword.len()..];
        let Some(open) = after.find('[') else {
            continue;
        };
        if !after[..open].trim().is_empty() {
            continue;
        }
        let body_start = start + keyword.len() + open + 1;
        let Some(close) = closing_bracket(&code[body_start..]) else {
            continue;
        };
        let body = &code[body_start..body_start + close];
        let words: Vec<String> = body
            .lines()
            .map(|l| l.split(';').next().unwrap_or(""))
            .flat_map(|l| {
                l.split_whitespace()
                    .map(|w| w.trim_matches('"').to_ascii_lowercase())
            })
            .collect();
        if words.iter().any(|w| w == present) {
            return code.to_owned();
        }
        let insert_at = body_start + close;
        let before = code[..insert_at].trim_end_matches(' ');
        return format!("{before} {item} {}", &code[insert_at..]);
    }
    format!("{keyword} [ {item} ]\n{code}")
}

/// The offset of the `]` that ends a list whose `[` came just before `text`, skipping comments
/// and strings (a `; [note]` comment inside the list is not its end).
fn closing_bracket(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            ';' => {
                for (_, c) in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '"' => {
                while let Some((_, c)) = chars.next() {
                    match c {
                        '\\' => {
                            chars.next();
                        }
                        '"' | '\n' => break,
                        _ => {}
                    }
                }
            }
            '[' => depth += 1,
            ']' if depth == 0 => return Some(i),
            ']' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// What adding the bridge to a model's folder does.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    /// Files written; existing files are kept.
    pub written: Vec<PathBuf>,
    pub kept: Vec<PathBuf>,
    /// Files listed in `logos.toml`.
    pub listed: Vec<String>,
}

/// Writes the bridge's files next to the model (keeping a settings file that exists, and
/// replacing the module and procedures with this version's) and lists them in `logos.toml`
/// when the folder is a project (roles `code`, `code`, `config`).
pub fn add_files(model_dir: &Path, settings: &BridgeSettings) -> Result<Added, String> {
    let mut added = Added {
        written: Vec::new(),
        kept: Vec::new(),
        listed: Vec::new(),
    };
    for (name, text) in [(NLS_FILE, NLS), (MODULE_FILE, MODULE)] {
        let path = model_dir.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{name}: {e}"))?;
        added.written.push(path);
    }
    let path = model_dir.join(SETTINGS_FILE);
    if path.exists() {
        added.kept.push(path);
    } else {
        std::fs::write(&path, settings.to_toml()).map_err(|e| format!("{SETTINGS_FILE}: {e}"))?;
        added.written.push(path);
    }
    if model_dir.join(logos_project::PROJECT_FILE).is_file() {
        let mut p = logos_project::Project::open(model_dir).map_err(|e| e.to_string())?;
        let present: Vec<String> = p
            .files()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|f| f.path)
            .collect();
        for (name, role) in [
            (NLS_FILE, logos_project::Role::Code),
            (MODULE_FILE, logos_project::Role::Code),
            (SETTINGS_FILE, logos_project::Role::Config),
        ] {
            if !present.iter().any(|f| f == name) {
                p.set_file(&logos_project::FileEntry::new(name, role))
                    .map_err(|e| e.to_string())?;
                added.listed.push(name.to_owned());
            }
        }
        p.save().map_err(|e| e.to_string())?;
    }
    Ok(added)
}

/// A first settings file: the shared provider and one agent type answering in text.
pub fn starter(provider: ProviderSettings, agent_type: &str) -> BridgeSettings {
    let mut s = BridgeSettings {
        provider,
        ..BridgeSettings::default()
    };
    s.agents.insert(
        agent_type.to_owned(),
        AgentType {
            response: "text".into(),
            on_failure: "retry".into(),
            retries: 2,
            ..AgentType::default()
        },
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> BridgeSettings {
        let mut s = starter(
            ProviderSettings {
                kind: "anthropic".into(),
                model: "claude-sonnet-4-6".into(),
                address_input: "ollama-base-url".into(),
                max_tokens: Some(300),
                ..ProviderSettings::default()
            },
            "households",
        );
        let h = s.agents.get_mut("households").unwrap();
        h.prompt = "You have [food-storage] food. \"Quoted\" \\ text".into();
        h.response = "choice".into();
        h.options = vec!["stay".into(), "move".into()];
        h.memory = 3;
        h.default = Some("stay".into());
        s.agents.insert(
            "farmers".into(),
            AgentType {
                response: "number".into(),
                range: Some((0.0, 10.0)),
                on_failure: "default".into(),
                default: Some("5".into()),
                provider: Some(ProviderSettings {
                    kind: "ollama".into(),
                    model: "gemma4".into(),
                    ..Default::default()
                }),
                ..AgentType::default()
            },
        );
        s.messages
            .insert("households".into(), vec!["households".into()]);
        s.decisions.insert(
            "migrate".into(),
            Decision {
                kind: "choice".into(),
                instructions: "Move?".into(),
                situation: "Food [food-storage]".into(),
                options: vec![
                    DecisionOption {
                        name: "stay".into(),
                        description: "Keep farming".into(),
                    },
                    DecisionOption {
                        name: "north".into(),
                        description: String::new(),
                    },
                ],
                agents: vec!["households".into()],
                provider: "jev".into(),
                pick: "sample".into(),
                ..Decision::default()
            },
        );
        s
    }

    #[test]
    fn settings_round_trip() {
        let s = sample();
        let text = s.to_toml();
        assert!(text.starts_with("# The Logos LLM bridge"), "{text}");
        assert!(
            !text.contains("[["),
            "arrays of tables need tomllib: {text}"
        );
        assert_eq!(BridgeSettings::from_toml(&text).unwrap(), s);
        assert_eq!(s.key_names(), vec!["ANTHROPIC_API_KEY", "JEV_API_KEY"]);
    }

    /// The module reads what Logos writes, with `tomllib` and with its own reader for Python
    /// versions without it. Skipped where there is no `python3` 3.11 or later.
    #[test]
    fn python_reads_what_logos_writes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(MODULE_FILE), MODULE).unwrap();
        std::fs::write(dir.path().join(SETTINGS_FILE), sample().to_toml()).unwrap();
        let script = "import sys, json, tomllib\nsys.path.insert(0, sys.argv[1])\nimport logos_llm\n\
            t = open(sys.argv[2], encoding='utf-8').read()\n\
            a = tomllib.loads(t); b = logos_llm._MiniToml(t).parse()\n\
            assert a == b, (a, b)\nlogos_llm.setup_text(t)\nprint(json.dumps(a))";
        let out = match std::process::Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(dir.path())
            .arg(dir.path().join(SETTINGS_FILE))
            .output()
        {
            Ok(o) => o,
            Err(_) => return,
        };
        let err = String::from_utf8_lossy(&out.stderr);
        if err.contains("No module named 'tomllib'") {
            return;
        }
        assert!(out.status.success(), "{err}");
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            v["agents"]["households"]["options"],
            serde_json::json!(["stay", "move"])
        );
        assert_eq!(v["agents"]["farmers"]["default"], 5);
        assert_eq!(
            v["decisions"]["migrate"]["options"][0]["description"],
            "Keep farming"
        );
    }

    #[test]
    fn a_bracket_in_a_comment_does_not_end_the_list() {
        let code = "extensions [\n  csv ; [reads files]\n]\nto go end\n";
        let out = include_in_code(code);
        assert!(
            out.starts_with(
                "__includes [ \"logos-llm.nls\" ]\nextensions [\n  csv ; [reads files]\n py ]"
            ),
            "{out}"
        );
    }

    #[test]
    fn includes_the_bridge_in_code() {
        let code = "extensions [ csv ]\n__includes [ \"util.nls\" ]\nglobals [ a ]\n";
        let out = include_in_code(code);
        assert_eq!(
            out,
            "extensions [ csv py ]\n__includes [ \"util.nls\" \"logos-llm.nls\" ]\nglobals [ a ]\n"
        );
        assert_eq!(include_in_code(&out), out);
        let bare = include_in_code("globals [ a ]\n; extensions [ x ] in a comment\n");
        assert!(
            bare.starts_with("__includes [ \"logos-llm.nls\" ]\nextensions [ py ]\nglobals"),
            "{bare}"
        );
        // A multi-line declaration with py in a comment only.
        let multi = include_in_code("extensions [\n  csv ; not py\n]\n");
        assert!(multi.contains("csv ; not py\n py ]"), "{multi}");
        assert_eq!(
            include_in_code("EXTENSIONS [ PY ]\n__includes [\"logos-llm.nls\"]"),
            "EXTENSIONS [ PY ]\n__includes [\"logos-llm.nls\"]"
        );
    }

    #[test]
    fn adds_files_to_a_project() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("m.nlogox"), "").unwrap();
        logos_project::Project::new(dir.path(), "m.nlogox")
            .unwrap()
            .save()
            .unwrap();
        let a = add_files(dir.path(), &sample()).unwrap();
        assert_eq!(a.written.len(), 3);
        assert_eq!(a.listed, vec![NLS_FILE, MODULE_FILE, SETTINGS_FILE]);
        let toml = std::fs::read_to_string(dir.path().join("logos.toml")).unwrap();
        assert!(
            toml.contains("logos-llm.nls") && toml.contains("config"),
            "{toml}"
        );
        // Adding again keeps the settings and lists nothing twice.
        std::fs::write(dir.path().join(SETTINGS_FILE), "format = 1\n").unwrap();
        let again = add_files(dir.path(), &sample()).unwrap();
        assert_eq!(again.kept.len(), 1);
        assert!(again.listed.is_empty());
        assert_eq!(
            std::fs::read_to_string(dir.path().join(SETTINGS_FILE)).unwrap(),
            "format = 1\n"
        );
    }
}
