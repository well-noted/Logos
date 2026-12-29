//! User settings, recent files and custom themes, kept in the app data folder. Nothing
//! here is ever written into a project folder or a model file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How many recent models the launcher lists.
const RECENT: usize = 12;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// The NetLogo install the user chose. None: look in the usual places.
    pub netlogo_home: Option<PathBuf>,
    /// Most recent first.
    pub recent: Vec<PathBuf>,
    /// A built-in theme id (`light`, `dark`, ...), `custom:<name>`, or empty to follow the
    /// system's light or dark setting.
    pub theme: String,
    /// Interface font size in pixels; 0 means the default.
    pub font_size: u32,
    /// Code font size in pixels; 0 means the default.
    pub code_font_size: u32,
    /// The AI features switch; `None` until the user sets it, which means on until the
    /// first-time walkthrough asks.
    pub ai_features: Option<bool>,
    /// The GABM features switch, separate from `ai_features`; `None` means on.
    pub gabm_features: Option<bool>,
    /// Providers for the assistant and the LLM bridge, chat models and decision APIs, as `ProviderConfig` objects. Keys are not here; each names its secret in the
    /// credential store. Kept as written, so an entry this version can't read (a provider
    /// of a kind it does not know) is neither an error nor lost.
    pub providers: Vec<serde_json::Value>,
    /// Clients of the local API the user allowed, per project, with the sorts of calls
    /// remembered for them: `{ "client", "project", "allowed": [category, ...] }`. Kept as
    /// written, like `providers`.
    pub api_clients: Vec<serde_json::Value>,
    /// Ids of the Logos IDE extensions the user turned off.
    pub disabled_ide_extensions: Vec<String>,
    /// Phones paired with the mobile companion, with their tokens' hashes only.
    pub companion_devices: Vec<crate::companion::Device>,
    /// The companion's port; 0 means the default. Whether it runs is not kept: it is off
    /// whenever Logos starts.
    pub companion_port: u16,
    /// Model files the user turned Remote control on for: the only models paired phones see.
    pub companion_models: Vec<PathBuf>,
    /// Keys Logos doesn't know yet, kept when the file is rewritten.
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

impl Settings {
    /// The AI switches and providers as the capability layer reads them.
    pub fn ai(&self) -> logos_capabilities::AiSettings {
        logos_capabilities::AiSettings {
            ai_features: self.ai_features.unwrap_or(true),
            gabm_features: self.gabm_features.unwrap_or(true),
            providers: self
                .providers
                .iter()
                .filter_map(|p| serde_json::from_value(p.clone()).ok())
                .collect(),
            pdfs: self.pdf_setting(),
        }
    }

    /// The user's limits on one run's `llm:` calls and tokens, kept as `llmMaxCalls` and
    /// `llmMaxTokens` (positive whole numbers; absent or anything else: no limit), as the
    /// variables the native engine reads.
    pub fn llm_limit_env(&self) -> Vec<(String, String)> {
        // The servers the user approved (`llmApprovedHosts`), which `llm:` may send to.
        let mut env = Vec::new();
        if let Some(a) = self
            .other
            .get("llmApprovedHosts")
            .and_then(|v| v.as_array())
        {
            let hosts: Vec<&str> = a.iter().filter_map(|h| h.as_str()).collect();
            if !hosts.is_empty() {
                env.push(("LOGOS_LLM_ALLOW_HOSTS".to_owned(), hosts.join(",")));
            }
        }
        env.extend(
            [
                ("llmMaxCalls", "LOGOS_LLM_MAX_CALLS"),
                ("llmMaxTokens", "LOGOS_LLM_MAX_TOKENS"),
            ]
            .into_iter()
            .filter_map(|(key, var)| {
                let n = self.other.get(key)?.as_u64().filter(|n| *n > 0)?;
                Some((var.to_owned(), n.to_string()))
            }),
        );
        env
    }

    /// How the assistant sends PDFs, kept as `assistantPdfs` (`native`, `text`
    /// or `ask`); native where the provider takes PDFs until the user chooses. A value this
    /// version doesn't know is the default, and is kept as written.
    pub fn pdf_setting(&self) -> logos_capabilities::PdfSetting {
        self.other
            .get("assistantPdfs")
            .and_then(|v| v.as_str())
            .map(logos_capabilities::PdfSetting::parse)
            .unwrap_or_default()
    }

    /// The engine the user chose in the walkthrough or Settings, kept as `engine`;
    /// a project's `[engine] kind` replaces it. `None` until chosen: NetLogo.
    pub fn engine_kind(&self) -> Option<logos_project::EngineKind> {
        self.other
            .get("engine")
            .and_then(|v| v.as_str())
            .and_then(logos_project::EngineKind::parse)
    }

    /// Parallel mode on the native engine as chosen in Settings, kept as `parallel`
    /// (`off`, `exact` or `fast`); a project's `[engine] parallel` replaces it. `None` until
    /// chosen: off.
    pub fn parallel(&self) -> Option<logos_project::ParallelSetting> {
        self.other
            .get("parallel")
            .and_then(|v| v.as_str())
            .and_then(logos_project::ParallelSetting::parse)
    }

    /// GPU diffusion on the native engine as chosen in Settings, kept as `gpu`; a project's
    /// `[engine] gpu` replaces it. `None` until chosen: off.
    pub fn gpu(&self) -> Option<bool> {
        self.other.get("gpu").and_then(|v| v.as_bool())
    }

    /// Machine code on the native engine as chosen in Settings, kept as `jit`; a project's
    /// `[engine] jit` replaces it. `None` until chosen: on where the engine has it on by
    /// default (`logos_experiment::native::jit_default`), off elsewhere.
    pub fn jit(&self) -> Option<bool> {
        self.other.get("jit").and_then(|v| v.as_bool())
    }

    /// NetLogo's reporter input bug on the native engine as chosen in Settings, kept as
    /// `netlogoLetQuirk`. `None` until chosen: on, as NetLogo does.
    pub fn netlogo_let_quirk(&self) -> Option<bool> {
        self.other.get("netlogoLetQuirk").and_then(|v| v.as_bool())
    }

    /// The Python the `py` extension uses on the native engine when the project names none
    /// kept as `python`; `None` until set.
    pub fn python(&self) -> Option<String> {
        self.other
            .get("python")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
    }

    /// How the assistant's changes on the flowchart are approved, kept as
    /// `chartAssistant`; Manual for everything until the user chooses.
    pub fn chart_approval(&self) -> logos_capabilities::ChartApproval {
        self.other
            .get("chartAssistant")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }

    /// The user's settings for new concept charts, kept as `flowchart`.
    pub fn chart_defaults(&self) -> Option<logos_project::flow::concept::ChartSettings> {
        self.other
            .get("flowchart")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    /// The default background of the Interface tab as chosen in Settings, kept as
    /// `interfaceBackground` (`#rrggbb`); `None` follows the theme. A model's own choice wins.
    pub fn interface_background(&self) -> Option<String> {
        self.other
            .get("interfaceBackground")
            .and_then(|v| v.as_str())
            .and_then(logos_project::background::valid)
    }

    /// Whether Logos looks for a newer version by itself, kept as `updateCheck`; on until the
    /// user turns it off in Settings (`update.rs`).
    pub fn update_check(&self) -> bool {
        self.other
            .get("updateCheck")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    /// The version the user chose to skip, kept as `updateSkip`: its notice isn't shown again,
    /// and a later version's is.
    pub fn update_skipped(&self) -> Option<String> {
        self.other
            .get("updateSkip")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
    }

    /// The sorts of calls remembered for a client in a project, if the user allowed it there.
    pub fn api_client(
        &self,
        client: &str,
        project: &Path,
    ) -> Option<Vec<logos_capabilities::Category>> {
        self.api_clients.iter().find_map(|c| {
            (c.get("client")?.as_str()? == client
                && Path::new(c.get("project")?.as_str()?) == project)
                .then(|| {
                    c.get("allowed")
                        .and_then(|a| a.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|v| serde_json::from_value(v.clone()).ok())
                                .collect()
                        })
                        .unwrap_or_default()
                })
        })
    }

    /// Remembers a client for a project, adding sorts of calls to what it may do unasked.
    pub fn allow_api_client(
        &mut self,
        client: &str,
        project: &Path,
        add: &[logos_capabilities::Category],
    ) {
        let mut allowed = self.api_client(client, project).unwrap_or_default();
        for c in add {
            if !allowed.contains(c) {
                allowed.push(*c);
            }
        }
        self.forget_api_client(client, project);
        self.api_clients.push(serde_json::json!({
            "client": client,
            "project": project.to_string_lossy(),
            "allowed": allowed,
        }));
    }

    pub fn forget_api_client(&mut self, client: &str, project: &Path) {
        self.api_clients.retain(|c| {
            !(c.get("client").and_then(|v| v.as_str()) == Some(client)
                && c.get("project").and_then(|v| v.as_str()).map(Path::new) == Some(project))
        });
    }

    pub fn add_recent(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT);
    }
}

/// Where settings live, and reading and writing them.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        Store { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn settings_path(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    pub fn themes_dir(&self) -> PathBuf {
        self.dir.join("themes")
    }

    /// The settings, or the defaults when the file is missing or unreadable. An unreadable
    /// file is kept as `settings.json.bad` so nothing the user set is lost silently.
    pub fn load(&self) -> Settings {
        let path = self.settings_path();
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(s) => s,
                Err(_) => {
                    let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        }
    }

    /// Writes the settings through a temporary file, so a crash never leaves half a file.
    pub fn save(&self, settings: &Settings) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
        write_atomically(&self.settings_path(), text.as_bytes())
    }

    /// Custom themes: (file stem, JSON text), sorted by name.
    pub fn custom_themes(&self) -> Vec<(String, String)> {
        let Ok(entries) = std::fs::read_dir(self.themes_dir()) else {
            return Vec::new();
        };
        let mut out: Vec<(String, String)> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let p = e.path();
                if p.extension()? != "json" {
                    return None;
                }
                let name = p.file_stem()?.to_string_lossy().into_owned();
                Some((name, std::fs::read_to_string(&p).ok()?))
            })
            .collect();
        out.sort();
        out
    }

    pub fn save_custom_theme(&self, name: &str, json: &str) -> Result<(), String> {
        if !valid_theme_name(name) {
            return Err(format!(
                "\"{name}\" can't be a theme name: use letters, digits, spaces, - and _"
            ));
        }
        serde_json::from_str::<serde_json::Value>(json)
            .map_err(|e| format!("not a theme file: {e}"))?;
        let dir = self.themes_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        write_atomically(&dir.join(format!("{name}.json")), json.as_bytes())
            .map_err(|e| e.to_string())
    }

    pub fn delete_custom_theme(&self, name: &str) -> Result<(), String> {
        if !valid_theme_name(name) {
            return Err(format!("no theme \"{name}\""));
        }
        std::fs::remove_file(self.themes_dir().join(format!("{name}.json")))
            .map_err(|e| e.to_string())
    }
}

fn valid_theme_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}

pub fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("")
    ));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// The Pythons a model's `py` extension uses on the native engine: its project's
/// `[python] interpreter` when the user confirmed it (one written outside the app, or on a
/// network path, is held and never started), then Logos's from Settings. A relative path with
/// a folder in it is the project folder's.
pub fn python_setting(
    store: Option<&Path>,
    dir: Option<&Path>,
    settings: Option<String>,
) -> logos_experiment::native::PythonSetting {
    use logos_project::confirmed::Interpreter;
    let mut python = logos_experiment::native::PythonSetting {
        settings,
        ..Default::default()
    };
    let Some(project) = dir.and_then(|d| logos_project::Project::open(d).ok()) else {
        return python;
    };
    match logos_project::confirmed::interpreter_for(store, &project) {
        Interpreter::Confirmed(i) => {
            let named = Path::new(&i);
            python.project = Some(if named.is_relative() && named.components().count() > 1 {
                project.dir().join(named).display().to_string()
            } else {
                i
            });
        }
        Interpreter::Held(i) | Interpreter::Network(i) => python.held = Some(i),
        Interpreter::Path => {}
    }
    python
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn llm_limits_become_variables_only_when_set_to_a_positive_number() {
        let mut s = Settings::default();
        assert!(s.llm_limit_env().is_empty());
        s.other.insert("llmMaxCalls".into(), 50.into());
        s.other.insert("llmMaxTokens".into(), 0.into());
        assert_eq!(
            s.llm_limit_env(),
            vec![("LOGOS_LLM_MAX_CALLS".to_owned(), "50".to_owned())]
        );
        s.other
            .insert("llmMaxCalls".into(), serde_json::Value::Null);
        s.other.insert("llmMaxTokens".into(), "12".into());
        assert!(s.llm_limit_env().is_empty());
    }

    #[test]
    fn approved_servers_become_the_hosts_the_engine_allows() {
        let mut s = Settings::default();
        s.other.insert(
            "llmApprovedHosts".into(),
            serde_json::json!(["a.example:443", "b.example:8080", 7]),
        );
        assert_eq!(
            s.llm_limit_env(),
            vec![(
                "LOGOS_LLM_ALLOW_HOSTS".to_owned(),
                "a.example:443,b.example:8080".to_owned()
            )]
        );
    }

    #[test]
    fn settings_round_trip_and_keep_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("logos"));
        assert_eq!(store.load(), Settings::default());
        std::fs::create_dir_all(store.dir()).unwrap();
        std::fs::write(
            store.settings_path(),
            r#"{"theme":"dark","future":{"a":1}}"#,
        )
        .unwrap();
        let mut s = store.load();
        assert_eq!(s.theme, "dark");
        s.add_recent(Path::new("/m/a.nlogox"));
        s.add_recent(Path::new("/m/b.nlogox"));
        s.add_recent(Path::new("/m/a.nlogox"));
        store.save(&s).unwrap();
        let back = store.load();
        assert_eq!(
            back.recent,
            vec![PathBuf::from("/m/a.nlogox"), PathBuf::from("/m/b.nlogox")]
        );
        assert_eq!(back.other["future"]["a"], 1);
    }

    #[test]
    fn the_update_check_is_on_until_turned_off_and_a_skipped_version_is_kept() {
        let s = Settings::default();
        assert!(s.update_check());
        assert_eq!(s.update_skipped(), None);
        let s: Settings =
            serde_json::from_str(r#"{"updateCheck":false,"updateSkip":"0.1.4"}"#).unwrap();
        assert!(!s.update_check());
        assert_eq!(s.update_skipped().as_deref(), Some("0.1.4"));
        // Anything but a boolean leaves it on.
        let s: Settings = serde_json::from_str(r#"{"updateCheck":"no"}"#).unwrap();
        assert!(s.update_check());
    }

    #[test]
    fn ai_settings_default_on_and_keep_unknown_providers() {
        let s = Settings::default();
        assert!(s.ai().ai_features && s.ai().gabm_features);
        let s: Settings = serde_json::from_str(
            r#"{"aiFeatures":false,"providers":[
                {"kind":"jev","model":"jev-1"},
                {"kind":"a-provider-from-later","model":"x"}]}"#,
        )
        .unwrap();
        let ai = s.ai();
        assert!(!ai.ai_features);
        assert!(ai.gabm_features);
        assert_eq!(ai.providers.len(), 1);
        assert_eq!(ai.providers[0].kind, logos_capabilities::ProviderKind::Jev);
        assert_eq!(ai.providers[0].key_name().as_deref(), Some("JEV_API_KEY"));
        let back: serde_json::Value = serde_json::to_value(&s).unwrap();
        assert_eq!(back["providers"][1]["kind"], "a-provider-from-later");
    }

    /// A settings file without these keys loads with PDFs native and no
    /// endpoint taking PDFs; the choices persist with the AI settings and survive a rewrite.
    #[test]
    fn pdf_settings_default_for_old_files_and_persist() {
        use logos_capabilities::PdfSetting;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        std::fs::write(
            store.settings_path(),
            r#"{"aiFeatures":true,"providers":[
                {"kind":"openai","model":"m","endpoint":"http://127.0.0.1:1234"},
                {"kind":"anthropic","model":"c"}]}"#,
        )
        .unwrap();
        let old = store.load();
        assert_eq!(old.pdf_setting(), PdfSetting::Native);
        let ai = old.ai();
        assert_eq!(ai.pdfs, PdfSetting::Native);
        assert_eq!(ai.providers.len(), 2);
        assert!(ai.providers.iter().all(|p| !p.takes_pdfs));

        let mut s = old;
        s.other.insert("assistantPdfs".into(), "ask".into());
        s.providers[0]["takesPdfs"] = true.into();
        store.save(&s).unwrap();
        let back = store.load();
        assert_eq!(back.ai().pdfs, PdfSetting::Ask);
        assert!(back.ai().providers[0].takes_pdfs);
        assert!(!back.ai().providers[1].takes_pdfs);

        for (written, expected) in [
            ("text", PdfSetting::Text),
            ("native", PdfSetting::Native),
            ("something-later", PdfSetting::Native),
        ] {
            let mut s = Settings::default();
            s.other.insert("assistantPdfs".into(), written.into());
            assert_eq!(s.pdf_setting(), expected, "{written}");
            // An unknown value is kept as written when the file is rewritten.
            let again: Settings =
                serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            assert_eq!(again.other["assistantPdfs"], written);
        }
    }

    #[test]
    fn remembered_api_clients() {
        use logos_capabilities::Category;
        let mut s = Settings::default();
        let p = Path::new("/models/aa4");
        assert_eq!(s.api_client("claude-code", p), None);
        s.allow_api_client("claude-code", p, &[]);
        assert_eq!(s.api_client("claude-code", p), Some(vec![]));
        s.allow_api_client("claude-code", p, &[Category::Edit]);
        s.allow_api_client("claude-code", p, &[Category::Edit, Category::Run]);
        assert_eq!(
            s.api_client("claude-code", p),
            Some(vec![Category::Edit, Category::Run])
        );
        assert_eq!(
            s.api_client("claude-code", Path::new("/models/other")),
            None
        );
        assert_eq!(s.api_clients.len(), 1);
        // A category this version doesn't know is skipped, not an error.
        s.api_clients[0]["allowed"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!("teleport"));
        assert_eq!(s.api_client("claude-code", p).unwrap().len(), 2);
        s.forget_api_client("claude-code", p);
        assert_eq!(s.api_client("claude-code", p), None);
    }

    #[test]
    fn unreadable_settings_are_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        std::fs::write(store.settings_path(), "{not json").unwrap();
        assert_eq!(store.load(), Settings::default());
        assert!(dir.path().join("settings.json.bad").is_file());
    }

    #[test]
    fn custom_themes() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        store
            .save_custom_theme("My theme", r#"{"base":"dark"}"#)
            .unwrap();
        assert!(store.save_custom_theme("../x", "{}").is_err());
        assert!(store.save_custom_theme("ok", "not json").is_err());
        assert_eq!(
            store.custom_themes(),
            vec![("My theme".to_string(), r#"{"base":"dark"}"#.to_string())]
        );
        store.delete_custom_theme("My theme").unwrap();
        assert!(store.custom_themes().is_empty());
    }

    /// the project's Python once the user confirmed it, held before; Logos's from
    /// Settings beside it.
    #[test]
    fn the_py_extension_gets_the_projects_python_and_logoss() {
        use logos_project::confirmed::{Part, confirm_project};
        let config = tempfile::tempdir().unwrap();
        let store = config.path().join("confirmed");
        let dir = tempfile::tempdir().unwrap();
        let mine = Some("C:/Python/python.exe".to_owned());
        // No project: Logos's only.
        let none = python_setting(Some(&store), Some(dir.path()), mine.clone());
        assert_eq!(none.settings, mine);
        assert_eq!((none.project, none.held), (None, None));
        // A project that arrives naming a Python: held.
        let mut p = logos_project::Project::new(dir.path(), "Model.nlogox").unwrap();
        p.set_python(&logos_project::Python {
            requirements: None,
            interpreter: Some("venv/Scripts/python.exe".into()),
        });
        p.save().unwrap();
        let held = python_setting(Some(&store), Some(dir.path()), mine.clone());
        assert_eq!(held.project, None);
        assert_eq!(held.held.as_deref(), Some("venv/Scripts/python.exe"));
        assert_eq!(held.settings, mine);
        // Confirmed: used, found in the project's folder.
        confirm_project(&store, dir.path(), Part::All).unwrap();
        let confirmed = python_setting(Some(&store), Some(dir.path()), None);
        assert_eq!(
            confirmed.project.map(PathBuf::from),
            Some(dir.path().join("venv/Scripts/python.exe"))
        );
        assert_eq!((confirmed.held, confirmed.settings), (None, None));
    }
}
