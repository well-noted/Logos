//! The Logos LLM bridge's capabilities: adding it to a model, and reading and
//! writing its settings, for the editor and for agents and scripts alike.

use std::path::{Path, PathBuf};

use logos_llm::bridge::{self, BridgeSettings, ProviderSettings};
use logos_nlogox::Nlogox;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::edit::Change;
use crate::{CallError, Capability, Category, Context, Preview};

fn folder(model: &Path) -> PathBuf {
    model.parent().map(Path::to_path_buf).unwrap_or_default()
}

fn failed(e: impl std::fmt::Display) -> CallError {
    CallError::failed(e.to_string())
}

/// The model's code before and after including the bridge.
fn code_change(cx: &Context, model: &Path) -> Result<(String, String), CallError> {
    let text = cx
        .host
        .text(model)
        .ok_or_else(|| CallError::not_found(format!("cannot read {}", model.display())))?;
    let m = Nlogox::parse(text.clone()).map_err(failed)?;
    let code = m.code().map_err(failed)?;
    let mut after = m;
    after
        .set_code(&bridge::include_in_code(&code))
        .map_err(failed)?;
    Ok((text, after.text().to_owned()))
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The provider every agent type uses unless it has its own.
    #[serde(default)]
    pub provider: Option<ProviderSettings>,
    /// A first agent type, such as a breed's name.
    #[serde(default)]
    pub agent_type: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddResult {
    pub change: Change,
    pub files: bridge::Added,
}

pub struct BridgeAdd;

impl Capability for BridgeAdd {
    const NAME: &'static str = "llm_bridge.add";
    const DESCRIPTION: &'static str = "Adds the Logos LLM bridge to the model: writes logos-llm.nls, logos_llm.py and logos-llm.toml next to it, lists them in logos.toml, and adds the bridge to the code's extensions and __includes.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = AddParams;
    type Output = AddResult;

    fn summary(_p: &AddParams) -> String {
        "Add the Logos LLM bridge".into()
    }

    fn preview(cx: &Context, p: &AddParams) -> Result<Preview, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let (before, after) = code_change(cx, &model)?;
        Ok(Preview {
            summary: format!(
                "Add the Logos LLM bridge: write {}, {} and {} next to the model and include it in the code",
                bridge::NLS_FILE,
                bridge::MODULE_FILE,
                bridge::SETTINGS_FILE
            ),
            change: Some(Change::between(
                &model,
                "Include the LLM bridge".into(),
                &before,
                &after,
            )),
        })
    }

    fn call(cx: &Context, p: AddParams) -> Result<AddResult, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let settings = bridge::starter(
            p.provider.unwrap_or_else(|| ProviderSettings {
                kind: "anthropic".into(),
                ..ProviderSettings::default()
            }),
            p.agent_type.as_deref().unwrap_or("turtles"),
        );
        let files = bridge::add_files(&folder(&model), &settings).map_err(failed)?;
        let (before, after) = cx
            .host
            .edit_model(&model, &cx.session.actor.label(), &mut |m| {
                let code = m.code().map_err(failed)?;
                m.set_code(&bridge::include_in_code(&code))
                    .map_err(failed)?;
                Ok("Included the LLM bridge".into())
            })?;
        Ok(AddResult {
            change: Change::between(&model, "Included the LLM bridge".into(), &before, &after),
            files,
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KeyState {
    pub name: String,
    /// Whether a run would get a value for it (project or user scope, or the environment).
    pub set: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BridgeState {
    /// Whether the model's folder has the bridge's settings file.
    pub present: bool,
    /// Whether the code includes `logos-llm.nls` and the `py` extension.
    pub included: bool,
    pub settings: BridgeSettings,
    /// The keys the settings need and whether each is set (values never leave the store).
    pub keys: Vec<KeyState>,
}

pub struct BridgeSettingsRead;

impl Capability for BridgeSettingsRead {
    const NAME: &'static str = "llm_bridge.settings";
    const DESCRIPTION: &'static str = "Reads the Logos LLM bridge's settings (logos-llm.toml): providers, agent types with their prompts and responses, messages and decisions, and whether the keys they need are set.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = SettingsParams;
    type Output = BridgeState;

    fn call(cx: &Context, p: SettingsParams) -> Result<BridgeState, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let dir = folder(&model);
        let settings = BridgeSettings::load(&dir).map_err(failed)?;
        let present = settings.is_some();
        let settings = settings.unwrap_or_default();
        let included = cx
            .host
            .text(&model)
            .and_then(|t| Nlogox::parse(t).ok())
            .and_then(|m| m.code().ok())
            .is_some_and(|c| bridge::include_in_code(&c) == c);
        let env = cx.host.environment(&dir);
        let keys = settings
            .key_names()
            .into_iter()
            .map(|name| KeyState {
                set: env.has_secret(&name),
                name,
            })
            .collect();
        Ok(BridgeState {
            present,
            included,
            settings,
            keys,
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSettingsParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    pub settings: BridgeSettings,
}

pub struct BridgeSetSettings;

impl BridgeSetSettings {
    fn paths(cx: &Context, p: &SetSettingsParams) -> Result<(PathBuf, String, String), CallError> {
        let model = cx.model(p.model.as_deref())?;
        let path = folder(&model).join(bridge::SETTINGS_FILE);
        let before = std::fs::read_to_string(&path).unwrap_or_default();
        Ok((path, before, p.settings.to_toml()))
    }
}

impl Capability for BridgeSetSettings {
    const NAME: &'static str = "llm_bridge.set_settings";
    const DESCRIPTION: &'static str = "Writes the Logos LLM bridge's settings (logos-llm.toml), replacing them. Keys are never stored there.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = SetSettingsParams;
    type Output = Change;

    fn summary(_p: &SetSettingsParams) -> String {
        "Change the LLM bridge's settings".into()
    }

    fn preview(cx: &Context, p: &SetSettingsParams) -> Result<Preview, CallError> {
        let (path, before, after) = BridgeSetSettings::paths(cx, p)?;
        Ok(Preview {
            summary: format!("Write {}", bridge::SETTINGS_FILE),
            change: Some(Change::between(
                &path,
                "Changed the LLM bridge's settings".into(),
                &before,
                &after,
            )),
        })
    }

    fn call(cx: &Context, p: SetSettingsParams) -> Result<Change, CallError> {
        let (path, before, after) = BridgeSetSettings::paths(cx, &p)?;
        crate::host::edit_text_file(&path, &after).map_err(failed)?;
        Ok(Change::between(
            &path,
            "Changed the LLM bridge's settings".into(),
            &before,
            &after,
        ))
    }
}

pub(crate) fn entries() -> Vec<crate::Entry> {
    vec![
        crate::entry::<BridgeAdd>(),
        crate::entry::<BridgeSettingsRead>(),
        crate::entry::<BridgeSetSettings>(),
    ]
}
